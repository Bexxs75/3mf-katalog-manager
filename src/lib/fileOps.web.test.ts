import { afterEach, beforeEach, expect, it, vi } from 'vitest';
vi.hoisted(() => vi.stubEnv('VITE_TARGET', 'web'));
import { authenticationFailed, canManageFiles, getSession, getSnapshot, login } from './webSession';
import { invoke } from './transport';
import { emptyWebTrash, fileOp, fileOpsBatch, restoreFilesWeb, subscribeFileOpsApplied, subscribeFileOpsRefresh, subscribeFileOpsTrashed, trashFolderWeb } from './fileOps';
let calls: {command:string; args:Record<string, unknown>}[];
let enabled = true;
let respond: (command:string) => Response;
beforeEach(async () => {
  calls=[]; enabled=true; respond=() => Response.json(null);
  vi.stubGlobal('fetch', vi.fn(async (url:string, options?:RequestInit) => {
    if (!url.includes('/invoke/')) return Response.json({authenticated:true,writable:true,fileOps:enabled,csrfToken:'token'});
    const command=url.split('/').pop()!; calls.push({command,args:JSON.parse(String(options?.body))}); return respond(command);
  }));
  await login('password');
});
afterEach(() => { authenticationFailed(401); vi.useRealTimers(); vi.unstubAllGlobals(); });
it('requires fileOps separately and revokes immediately on restart_required', async () => {
  expect(canManageFiles()).toBe(true); enabled=false; await getSession();
  await expect(invoke('rename_file',{fileId:'1',name:'new'})).rejects.toMatchObject({expected:true}); expect(calls).toHaveLength(0);
  enabled=true; await getSession(); respond=()=>Response.json({kind:'restart_required',opIds:['abc123']},{status:503});
  await expect(fileOp('rename_file',{fileId:'1',name:'new'})).rejects.toMatchObject({message:expect.stringContaining('abc123')});
  expect(canManageFiles()).toBe(false); expect(getSnapshot().fileOps).toBe(false);
});
it('refreshes ambiguous failures without repeating writes', async () => {
  const refresh=vi.fn(); const off=subscribeFileOpsRefresh(refresh);
  respond=()=>{throw new TypeError('network');};
  await expect(fileOp('rename_file',{fileId:'1',name:'new'})).rejects.toBeDefined();
  expect(calls).toHaveLength(1); expect(refresh).toHaveBeenCalledOnce(); off();
});
it('chunks batches at 200, shows each failed ID and stops unstarted work', async () => {
  respond=()=>Response.json([{id:'1',ok:true},{id:'2',ok:false,kind:'cross_device'}]);
  await expect(fileOpsBatch('delete_files',Array.from({length:201},(_,i)=>String(i+1)))).rejects.toMatchObject({message:expect.stringMatching(/2:[\s\S]*201:/)});
  expect((calls[0].args.fileIds as string[])).toHaveLength(200); expect(calls).toHaveLength(1);
});
it('empties only the frozen token snapshot and reports every block', async () => {
  vi.useFakeTimers();
  respond=command=>Response.json(command==='empty_trash_start'?{token:'snapshot',remaining:201}:calls.filter(c=>c.command==='empty_trash_block').length===1?{results:[{id:'1',ok:true}],remaining:1}:{results:[{id:'2',ok:true}],remaining:0});
  const progress=vi.fn(); const pending=emptyWebTrash({count:201,bytes:4,maxDeletedAt:'date'},'secret',progress);
  await vi.runAllTimersAsync(); await pending;
  expect(calls.map(c=>c.command)).toEqual(['empty_trash_start','empty_trash_block','empty_trash_block']);
  expect(calls[0].args).toEqual({expectedCount:201,maxDeletedAt:'date',password:'secret'});
  expect(calls[1].args).toEqual({token:'snapshot'}); expect(progress).toHaveBeenLastCalledWith(201,201);
  expect(JSON.stringify(getSnapshot())).not.toContain('secret');
});
it('retries an explicit pre-start rate limit once and uses a fresh capability check', async () => {
  vi.useFakeTimers(); respond=()=>calls.length===1?Response.json({kind:'rate_limited'},{status:429,headers:{'Retry-After':'1'}}):Response.json(null);
  const pending=fileOp('rename_file',{fileId:'1',name:'new'}); await vi.runAllTimersAsync(); await pending; expect(calls).toHaveLength(2);
  calls=[];
  const revoked=fileOp('rename_file',{fileId:'1',name:'new'}); const rejection=expect(revoked).rejects.toBeDefined();
  await vi.advanceTimersByTimeAsync(0); authenticationFailed(401); await vi.runAllTimersAsync(); await rejection; expect(calls).toHaveLength(1);
});
it('never retries backup or restart failures even with an erroneous Retry-After', async () => {
  respond=()=>Response.json({kind:'backup_failed'},{status:503,headers:{'Retry-After':'0'}});
  await expect(fileOp('delete_files',{fileIds:['1']})).rejects.toBeDefined(); expect(calls).toHaveLength(1);
});
it('does not continue the snapshot on not_started or an uncertain block response', async () => {
  respond=command=>command==='empty_trash_start'?Response.json({token:'snapshot',remaining:2}):Response.json({results:[{id:'1',ok:false,kind:'not_started'}],remaining:1});
  const progress=vi.fn(); await expect(emptyWebTrash({count:2,bytes:0,maxDeletedAt:null},'secret',progress)).rejects.toBeDefined();
  expect(calls).toHaveLength(2); expect(progress).toHaveBeenLastCalledWith(1,2);
});
it('revokes fileOps for restart_required inside an HTTP 200 batch, even after another failure', async () => {
  respond=()=>Response.json([{id:'1',ok:false,kind:'conflict'},{id:'2',ok:false,kind:'restart_required'}]);
  await expect(fileOp('delete_files',{fileIds:['1','2']})).rejects.toBeDefined(); expect(canManageFiles()).toBe(false);
});
it('does not replay a pending write after logout and a new login', async () => {
  vi.useFakeTimers(); respond=()=>Response.json({kind:'rate_limited'},{status:429,headers:{'Retry-After':'1'}});
  const pending=fileOp('rename_file',{fileId:'1',name:'new'}); const rejected=expect(pending).rejects.toBeDefined();
  await vi.advanceTimersByTimeAsync(0); authenticationFailed(401);
  vi.mocked(fetch).mockResolvedValueOnce(Response.json({authenticated:true,writable:true,fileOps:true,csrfToken:'new-token'}));
  await login('password'); expect(canManageFiles()).toBe(true);
  await vi.runAllTimersAsync(); await rejected; expect(calls).toHaveLength(1);
});
it('resets file management on password change requirement and logout', async () => {
  authenticationFailed(403,'password_change_required'); expect(canManageFiles()).toBe(false); expect(getSnapshot().fileOps).toBe(false);
  await login('password'); expect(canManageFiles()).toBe(true); authenticationFailed(401); expect(canManageFiles()).toBe(false);
});

it('trashes a folder in blocks, pauses between them and reports the outcome in the desktop shape', async () => {
  vi.useFakeTimers();
  respond = command => Response.json(command === 'trash_folder_start' ? { token: 'folder-token', remaining: 202 }
    : calls.filter(c => c.command === 'trash_folder_block').length === 1
      ? { results: [{ id: '1', ok: true }, { id: '2', ok: false, kind: 'cross_device' }], remaining: 2 }
      : { results: [{ id: '3', ok: true }, { id: '4', ok: false, kind: 'not_started' }], remaining: 1 });
  respond = (inner => (command: string) => {
    const blocks = calls.filter(c => c.command === 'trash_folder_block').length;
    if (command === 'trash_folder_block' && blocks === 3) return Response.json({ results: [{ id: '5', ok: true }], remaining: 0, removedFolderCount: 3 });
    return inner(command);
  })(respond);
  const progress = vi.fn(); const pending = trashFolderWeb('7', progress);
  await vi.runAllTimersAsync();
  const result = await pending;
  expect(calls.map(c => c.command)).toEqual(['trash_folder_start', 'trash_folder_block', 'trash_folder_block', 'trash_folder_block']);
  expect(calls[0].args).toEqual({ folderId: '7' }); expect(calls[1].args).toEqual({ token: 'folder-token' });
  expect(result).toEqual({ trashedModelCount: 3, trashedFileIds: ['1', '3', '5'], failed: [{ fileId: '2', path: '', reason: 'cross_device' }], removedFolderCount: 3, keptOnDisk: [] });
  expect(progress.mock.calls.map(call => call.join('/'))).toEqual(['0/202', '200/202', '201/202', '202/202']);
});
it('stops a folder trash that makes no progress instead of repeating the block', async () => {
  vi.useFakeTimers();
  respond = command => Response.json(command === 'trash_folder_start' ? { token: 't', remaining: 1 } : { results: [{ id: '1', ok: false, kind: 'not_started' }], remaining: 1 });
  const pending = trashFolderWeb('7'); const settled = expect(pending).rejects.toMatchObject({ kind: 'not_started' });
  await vi.runAllTimersAsync(); await settled;
  expect(calls.filter(c => c.command === 'trash_folder_block')).toHaveLength(1);
});
it('keeps what earlier blocks moved when a later block fails, so the caller can still offer Undo', async () => {
  vi.useFakeTimers();
  respond = command => {
    if (command === 'trash_folder_start') return Response.json({ token: 't', remaining: 202 });
    return calls.filter(c => c.command === 'trash_folder_block').length === 1
      ? Response.json({ results: [{ id: '1', ok: true }, { id: '2', ok: true }], remaining: 2 })
      : Response.json({ kind: 'rate_limited' }, { status: 429, headers: { 'Retry-After': '900' } });
  };
  const pending = trashFolderWeb('7'); const settled = expect(pending).rejects.toMatchObject({
    expected: true,
    partial: { trashedModelCount: 2, trashedFileIds: ['1', '2'], failed: [], removedFolderCount: 0, keptOnDisk: [] },
  });
  await vi.runAllTimersAsync(); await settled;
  await expect(pending).rejects.toHaveProperty('message');
});
it('carries no partial result when the first block already fails', async () => {
  vi.useFakeTimers();
  respond = command => command === 'trash_folder_start' ? Response.json({ token: 't', remaining: 2 }) : Response.json({ kind: 'conflict' }, { status: 409 });
  const pending = trashFolderWeb('7'); const settled = expect(pending).rejects.not.toHaveProperty('partial');
  await vi.runAllTimersAsync(); await settled;
});
it('does not trash a folder without file management permission', async () => {
  enabled = false; await getSession();
  await expect(trashFolderWeb('7')).rejects.toMatchObject({ expected: true });
  expect(calls).toHaveLength(0);
});

it('tells once per run which models a delete moved to the trash, also when a later chunk fails', async () => {
  const trashedRuns: string[][] = []; const off = subscribeFileOpsTrashed(ids => trashedRuns.push([...ids]));
  await fileOpsBatch('delete_files', ['1', '2']);
  expect(trashedRuns).toEqual([['1', '2']]);
  // Two chunks: the first is applied, the second is refused; only the first one's models are in the trash.
  trashedRuns.length = 0;
  respond = () => calls.length === 2 ? Response.json(null) : Response.json({ kind: 'conflict' }, { status: 409 });
  calls = [{ command: 'placeholder', args: {} }];
  const ids = Array.from({ length: 201 }, (_, i) => String(i + 1));
  await expect(fileOpsBatch('delete_files', ids)).rejects.toBeDefined();
  expect(trashedRuns).toEqual([ids.slice(0, 200)]);
  // Other batches are no business of the undo.
  trashedRuns.length = 0; respond = () => Response.json([{ id: '1', ok: true }]);
  await fileOpsBatch('move_files_to_folder', ['1'], { folderId: '9' });
  expect(trashedRuns).toEqual([]);
  off();
});
it('reports only the models of a partly refused delete chunk that the server moved', async () => {
  const trashedRuns: string[][] = []; const off = subscribeFileOpsTrashed(ids => trashedRuns.push([...ids]));
  respond = () => Response.json([{ id: '1', ok: true }, { id: '2', ok: false, kind: 'cross_device' }]);
  await expect(fileOpsBatch('delete_files', ['1', '2'])).rejects.toBeDefined();
  expect(trashedRuns).toEqual([['1']]);
  off();
});
it('restores models one request each, keeps going after a refusal and reloads once', async () => {
  const refresh = vi.fn(); const offRefresh = subscribeFileOpsRefresh(refresh);
  const applied: string[][] = []; const offApplied = subscribeFileOpsApplied(ids => applied.push([...ids]));
  respond = () => calls.length === 2 ? Response.json({ kind: 'trash_missing' }, { status: 409 })
    : calls.length === 3 ? Response.json({ companions_kept_in_trash: 2 }) : Response.json(null);
  const results = await restoreFilesWeb(['1', '2', '3', '1']);
  expect(calls.map(c => [c.command, c.args.fileId])).toEqual([['restore_file', '1'], ['restore_file', '2'], ['restore_file', '3']]);
  expect(results.map(r => [r.id, r.status])).toEqual([['1', 'restored'], ['2', 'failed'], ['3', 'restored']]);
  expect(results[1].reason).toEqual(expect.any(String)); expect(results[1].reason).not.toBe('');
  expect(results[2].companionsKeptInTrash).toBe(2);
  expect(applied).toEqual([['1', '3']]); expect(refresh).toHaveBeenCalledOnce();
  offRefresh(); offApplied();
});
it.each([
  ['de', 'Die Datei gibt es nicht mehr. Der Eintrag bleibt entfernt; er kann endgültig gelöscht werden.'],
  ['en', 'The file no longer exists. The entry stays removed; it can be deleted permanently.'],
])('explains a missing original in %s and continues restoring the batch', async (lang, message) => {
  vi.stubGlobal('document', { documentElement: { lang } });
  respond = () => calls.length === 2 ? Response.json({ kind: 'source_missing' }, { status: 409 }) : Response.json(null);
  const results = await restoreFilesWeb(['1', '2', '3']);
  expect(results.map(r => r.status)).toEqual(['restored', 'failed', 'restored']);
  expect(results[1]).toMatchObject({ id: '2', reason: message });
});

it('does not restore without file management permission and stops when it is lost on the way', async () => {
  respond = () => Response.json({ kind: 'restart_required' }, { status: 503 });
  const results = await restoreFilesWeb(['1', '2']);
  expect(calls).toHaveLength(1); expect(results.map(r => r.status)).toEqual(['failed', 'failed']);
  expect(canManageFiles()).toBe(false);
  calls = [];
  await expect(restoreFilesWeb(['1'])).rejects.toMatchObject({ expected: true });
  expect(calls).toHaveLength(0);
});

it('explains an occupied folder name without a generic refresh warning', async () => {
  respond = () => Response.json({ kind: 'folder_exists' }, { status: 409 });
  await expect(fileOp('create_folder', { parentId: '1', name: 'A' })).rejects.toMatchObject({
    plain: true, message: expect.stringContaining('Ordner oder eine Datei'),
  });
});
