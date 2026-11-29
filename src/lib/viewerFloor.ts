import * as THREE from 'three';

/** Resolve CSS Color 4 tokens through the browser's color implementation. */
export function gridColor(element: HTMLElement): THREE.Color {
  const token = getComputedStyle(element).getPropertyValue('--grid').trim();
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 1;
  const context = canvas.getContext('2d');
  if (context && token) {
    context.fillStyle = token;
    context.fillRect(0, 0, 1, 1);
    const [r, g, b] = context.getImageData(0, 0, 1, 1).data;
    return new THREE.Color().setRGB(r / 255, g / 255, b / 255, THREE.SRGBColorSpace);
  }
  return new THREE.Color(0xaaaaaa);
}

/** One transparent plane: procedural grid and soft contact shadow, no shadow map. */
export function createViewerFloor(element: HTMLElement) {
  const material = new THREE.ShaderMaterial({
    transparent: true,
    toneMapped: false,
    depthWrite: false,
    uniforms: { gridColor: { value: gridColor(element) }, cells: { value: 24 }, modelSpan: { value: 1 } },
    vertexShader: `varying vec2 floorUv;
      void main() { floorUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
    fragmentShader: `varying vec2 floorUv;
      uniform vec3 gridColor;
      uniform float cells;
      uniform float modelSpan;
      void main() {
        vec2 coord = floorUv * cells;
        vec2 line = abs(fract(coord - 0.5) - 0.5) / max(fwidth(coord), vec2(0.0001));
        float grid = 1.0 - min(min(line.x, line.y), 1.0);
        float radius = length((floorUv - 0.5) * 2.0) / modelSpan;
        float fade = 1.0 - smoothstep(0.45, 1.0, radius);
        float shadow = (1.0 - smoothstep(0.0, 0.65, radius)) * 0.17;
        float alpha = grid * fade * 0.65;
        gl_FragColor = vec4(mix(vec3(0.0), gridColor, alpha / max(alpha + shadow, 0.0001)), alpha + shadow);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
      }`,
  });
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), material);
  floor.rotation.x = -Math.PI / 2;
  floor.visible = false;
  return floor;
}

/**
 * Size and place the floor under a bounding box (Y-up world), exactly as the
 * catalog viewer does: 1.6 times the largest extent, a hair below the lowest
 * point so a model standing on it never z-fights with the grid. `minimum`
 * widens the floor, e.g. to cover a print bed that is larger than the model.
 */
export function placeViewerFloor(floor: THREE.Mesh, box: THREE.Box3, minimum = 0) {
  if (box.isEmpty()) { floor.visible = false; return; }
  const size = box.getSize(new THREE.Vector3());
  const modelFloor = Math.max(size.x, size.y, size.z, 1) * 1.6;
  const floorSize = Math.max(modelFloor, minimum);
  const center = box.getCenter(new THREE.Vector3());
  floor.scale.set(floorSize, floorSize, 1);
  // A wider floor keeps the cell size, the fade-out and the contact shadow of the model-sized one.
  const uniforms = (floor.material as THREE.ShaderMaterial).uniforms;
  uniforms.cells.value = 24 * floorSize / modelFloor;
  uniforms.modelSpan.value = modelFloor / floorSize;
  floor.position.set(center.x, box.min.y - floorSize * 0.0001, center.z);
  floor.visible = true;
}

/** Keep the grid colour in step with the light/dark theme; returns the disconnect function. */
export function watchViewerFloorTheme(container: HTMLElement, floor: ReturnType<typeof createViewerFloor>, onChange: () => void) {
  const observer = new MutationObserver(() => {
    floor.material.uniforms.gridColor.value.copy(gridColor(container));
    onChange();
  });
  const appRoot = container.closest('[data-app]');
  if (appRoot) observer.observe(appRoot, { attributes: true, attributeFilter: ['data-app'] });
  return () => observer.disconnect();
}

/** The catalog viewer's lighting rig (hemisphere, key and weak fill); shared so every 3D view reads the same. */
export function addViewerLights(scene: THREE.Scene) {
  scene.add(new THREE.HemisphereLight(0xffffff, 0x706458, 1.0));
  const key = new THREE.DirectionalLight(0xffffff, 1.1);
  key.position.set(2, 3, 0.5);
  scene.add(key);
  const fill = new THREE.DirectionalLight(0xffffff, 0.15);
  fill.position.set(-1, -0.4, -1);
  scene.add(fill);
}
