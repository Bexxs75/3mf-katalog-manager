// 4-byte LE header length, space-padded JSON { meshes, palette }, then
// Float32 positions/normals and Uint32 indices, all 4-byte aligned.
// The decoder also accepts the original array header (without colors).
// `filament` is the slicer's filament slot for Bambu Studio / OrcaSlicer colors.
export interface GeometryColor { name: string; color: string; filament?: number }
export interface GeometryGroup { start: number; count: number; colorIndex: number | null }
export interface ParsedMesh {
  position: Float32Array;
  normal: Float32Array | null;
  index: Uint32Array;
  plate?: number | null;
  objectName?: string;
  /** 3MF: the build object (figure) this mesh belongs to, as the splitter engine names it. */
  objectId?: number;
  groups?: GeometryGroup[];
}
export interface GeometryPlate { number: number; name: string | null }
export interface ModelGeometry {
  meshes: ParsedMesh[];
  palette: GeometryColor[];
  plates: GeometryPlate[];
  // The file has color information the preview could not show.
  colorsUnresolved: boolean;
  // Subdivided painted triangles show only their main color.
  paintSimplified: boolean;
  // Splitter view: the triangles of the file as read, and whether fewer are shown (simplified).
  sourceTriangles?: number;
  simplified: boolean;
  // Splitter view: every filament slot of the slicer project, also those no triangle uses.
  filaments?: GeometryColor[];
}
interface MeshHeaderEntry {
  vertexCount: number;
  hasNormal: boolean;
  indexCount: number;
  plate?: number | null;
  objectName?: string;
  objectId?: number;
  groups?: GeometryGroup[];
}
export function decodeModelGeometry(buffer: ArrayBuffer): ModelGeometry {
  const view = new DataView(buffer);
  const headerLen = view.getUint32(0, true);
  const raw = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, headerLen)));
  const headers: MeshHeaderEntry[] = Array.isArray(raw) ? raw : raw.meshes;
  const palette: GeometryColor[] = Array.isArray(raw) ? [] : raw.palette;
  let offset = 4 + headerLen;
  const meshes: ParsedMesh[] = [];
  for (const header of headers) {
    const position = new Float32Array(buffer, offset, header.vertexCount * 3);
    offset += position.byteLength;
    let normal: Float32Array | null = null;
    if (header.hasNormal) {
      normal = new Float32Array(buffer, offset, header.vertexCount * 3);
      offset += normal.byteLength;
    }
    const index = new Uint32Array(buffer, offset, header.indexCount);
    offset += index.byteLength;
    meshes.push({ position, normal, index, objectName: header.objectName, groups: header.groups, plate: header.plate,
      ...(typeof header.objectId === 'number' && { objectId: header.objectId }) });
  }
  const flags = Array.isArray(raw) ? {} : raw;
  return { meshes, palette, plates: flags.plates ?? [],
    colorsUnresolved: flags.colorsUnresolved === true, paintSimplified: flags.paintSimplified === true,
    sourceTriangles: typeof flags.sourceTriangles === 'number' ? flags.sourceTriangles : undefined, simplified: flags.simplified === true,
    ...(Array.isArray(flags.filaments) && { filaments: flags.filaments as GeometryColor[] }) };
}
