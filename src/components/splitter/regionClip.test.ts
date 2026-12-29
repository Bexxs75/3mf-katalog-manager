import * as THREE from 'three';
import { expect, it } from 'vitest';
import type { CutPlane, CutRegion } from '../../lib/splitPlanes';
import { applyRegionClip } from './regionClip';

it('keeps walls flush with the cut face although single precision moved them outwards', () => {
  const clip = (region: CutRegion) => {
    const plane: CutPlane = { origin: [0, 0, 0], normal: [0, 0, 1], region };
    const material = new THREE.MeshBasicMaterial();
    applyRegionClip(material, [{ plane, side: 1, skipped: [] }]);
    const shader = { uniforms: {}, vertexShader: '', fragmentShader: '' } as unknown as THREE.WebGLProgramParametersWithUniforms;
    material.onBeforeCompile(shader, null as unknown as THREE.WebGLRenderer);
    return shader.uniforms.uRegA.value[0] as THREE.Vector4;
  };
  const wall = Math.fround(20.1) / 2;
  const rect = clip({ shape: 'rect', width: 20.1, height: 20.1, centerU: 0, centerV: 0, rotationDeg: 0 });
  for (const half of [rect.z, rect.w, clip({ shape: 'circle', radius: 10.05, centerU: 0, centerV: 0 } as CutRegion).z]) {
    expect(half).toBeGreaterThan(wall);
    expect(half).toBeLessThan(wall + 0.01);
  }
});
