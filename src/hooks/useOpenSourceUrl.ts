import { useState } from 'react';
import { openSourceUrl } from '../lib/api/files';
import { toAppError, type AppError } from '../lib/errors';

/** Opens a model's source link in the default browser (desktop). The error belongs to its address and goes away with it. */
export function useOpenSourceUrl(url: string | null | undefined) {
  const [failed, setFailed] = useState<{ url: string; error: AppError } | null>(null);
  const open = () => {
    if (!url) return;
    setFailed(null);
    openSourceUrl(url).catch(e => {
      console.error('Opening the source link failed', e);
      setFailed({ url, error: toAppError(e) });
    });
  };
  return { open, error: failed && failed.url === url ? failed.error : null };
}
