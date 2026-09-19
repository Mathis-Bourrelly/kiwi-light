import { useEffect, useRef } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";

// Raw 0-255 pixel values are the final intended brightness — skip three's
// sRGB/linear reinterpretation so colors aren't reshaped on their way to screen.
THREE.ColorManagement.enabled = false;

type Pixel = { r: number; g: number; b: number; w: number };
type BarPosition = { x: number; z: number; rotation: number };

interface Props {
  bars: number;
  pixelsPerBar: number;
  frame: Pixel[];
  barLayout: BarPosition[];
  onMoveBar: (index: number, x: number, z: number, rotation: number) => void;
}

const PIXEL_SPACING = 0.06;
const BAR_WIDTH = 0.1;
const BAR_DEPTH = 0.1;
const DIFFUSER_RADIUS = 0.055;
const RADIAL_SEGMENTS = 10;
const TRIPOD_HEIGHT = 0.3;
const TRIPOD_SPREAD = 0.32;
const DEFAULT_BAR_SPACING = 0.5;
const ROTATE_STEP = Math.PI / 6; // 30°, snapped rotation increment

/** Anything that can be picked up, dragged, and rotated (snapped to 30°
 * increments). Furniture has no `onTransform` — moving/rotating it is purely
 * cosmetic and isn't persisted. */
interface Draggable {
  group: THREE.Group;
  outline: THREE.Mesh;
  onTransform?: (x: number, z: number, rotationY: number) => void;
}

function pixelIndexForVertexY(y: number, barLength: number, pixelsPerBar: number): number {
  const t = THREE.MathUtils.clamp((y + barLength / 2) / barLength, 0, 1);
  return Math.min(pixelsPerBar - 1, Math.round(t * (pixelsPerBar - 1)));
}

/** A vertex-colored tube running the bar's length, one band per pixel
 * (docs section 6: WebGL/Three.js simulator). */
function buildTube(radius: number, barLength: number, pixelsPerBar: number, material: THREE.MeshBasicMaterial) {
  const geometry = new THREE.CylinderGeometry(radius, radius, barLength, RADIAL_SEGMENTS, pixelsPerBar, true);
  const positions = geometry.attributes.position;
  const vertexPixelMap = new Int32Array(positions.count);
  for (let v = 0; v < positions.count; v++) {
    vertexPixelMap[v] = pixelIndexForVertexY(positions.getY(v), barLength, pixelsPerBar);
  }
  const colorArray = new Float32Array(positions.count * 3);
  geometry.setAttribute("color", new THREE.BufferAttribute(colorArray, 3));
  const mesh = new THREE.Mesh(geometry, material);
  return { mesh, geometry, colorArray, vertexPixelMap };
}

function makeLeg(top: THREE.Vector3, bottom: THREE.Vector3, material: THREE.Material): THREE.Mesh {
  const direction = new THREE.Vector3().subVectors(bottom, top);
  const length = direction.length();
  const geometry = new THREE.CylinderGeometry(0.012, 0.018, length, 6);
  const mesh = new THREE.Mesh(geometry, material);
  mesh.position.copy(top).addScaledVector(direction, 0.5);
  mesh.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), direction.clone().normalize());
  return mesh;
}

function makeOutline(geometry: THREE.BufferGeometry, material: THREE.Material, scale: number): THREE.Mesh {
  const outline = new THREE.Mesh(geometry, material);
  outline.scale.setScalar(scale);
  outline.visible = false;
  return outline;
}

/** A small table + two chairs + two monitors, back to back — a 1v1 tournament
 * station sitting in front of the rig, purely for scene context. Each piece
 * is its own group so it can be dragged independently of the others. */
function addSmashSetup(
  scene: THREE.Scene,
  disposables: Array<{ dispose: () => void }>,
  outlineMaterial: THREE.Material,
  setupZ: number,
  registerDraggable: (draggable: Draggable) => void,
) {
  const tableMaterial = new THREE.MeshStandardMaterial({ color: 0x3b2a1a, roughness: 0.6 });
  const chairMaterial = new THREE.MeshStandardMaterial({ color: 0x202020, roughness: 0.7 });
  const screenFrameMaterial = new THREE.MeshStandardMaterial({ color: 0x111111, roughness: 0.4, metalness: 0.4 });
  const screenGlowMaterial = new THREE.MeshBasicMaterial({ color: 0x2a6fdb });
  disposables.push(tableMaterial, chairMaterial, screenFrameMaterial, screenGlowMaterial);

  // The table's long axis runs along Z, connecting the two players — screens
  // sit along that same length, one at each end, facing back toward its player.
  const tableCrossWidth = 0.8;
  const tableLength = 1.7;
  const tableHeight = 0.42;
  const half = tableLength / 2;

  const tableGroup = new THREE.Group();
  tableGroup.position.set(0, 0, setupZ);
  scene.add(tableGroup);

  const tabletopGeo = new THREE.BoxGeometry(tableCrossWidth, 0.04, tableLength);
  const tabletop = new THREE.Mesh(tabletopGeo, tableMaterial);
  tabletop.position.set(0, tableHeight, 0);
  tableGroup.add(tabletop);
  disposables.push(tabletopGeo);

  const legGeo = new THREE.BoxGeometry(0.04, tableHeight, 0.04);
  disposables.push(legGeo);
  for (const sx of [-1, 1]) {
    for (const sz of [-1, 1]) {
      const leg = new THREE.Mesh(legGeo, tableMaterial);
      leg.position.set(sx * (tableCrossWidth / 2 - 0.06), tableHeight / 2, sz * (tableLength / 2 - 0.06));
      tableGroup.add(leg);
    }
  }

  for (const side of [-1, 1] as const) {
    const monitorZ = side * (half - 0.12);
    const facing = side > 0 ? Math.PI : 0;

    const standGeo = new THREE.BoxGeometry(0.03, 0.15, 0.03);
    const stand = new THREE.Mesh(standGeo, screenFrameMaterial);
    stand.position.set(0, tableHeight + 0.09, monitorZ);
    tableGroup.add(stand);
    disposables.push(standGeo);

    const screenGeo = new THREE.BoxGeometry(0.45, 0.28, 0.02);
    const screen = new THREE.Mesh(screenGeo, screenFrameMaterial);
    screen.position.set(0, tableHeight + 0.31, monitorZ);
    screen.rotation.y = facing;
    tableGroup.add(screen);
    disposables.push(screenGeo);

    const glowGeo = new THREE.PlaneGeometry(0.4, 0.23);
    const glow = new THREE.Mesh(glowGeo, screenGlowMaterial);
    glow.position.set(0, tableHeight + 0.31, monitorZ + side * 0.011);
    glow.rotation.y = facing;
    tableGroup.add(glow);
    disposables.push(glowGeo);
  }

  const tableOutlineGeo = new THREE.BoxGeometry(tableCrossWidth, tableHeight, tableLength);
  const tableOutline = makeOutline(tableOutlineGeo, outlineMaterial, 1.08);
  tableOutline.position.set(0, tableHeight / 2, 0);
  tableGroup.add(tableOutline);
  disposables.push(tableOutlineGeo);
  registerDraggable({ group: tableGroup, outline: tableOutline });

  for (const side of [-1, 1] as const) {
    const chairGroup = new THREE.Group();
    chairGroup.position.set(0, 0, setupZ + side * (half + 0.35));
    scene.add(chairGroup);

    const seatGeo = new THREE.BoxGeometry(0.4, 0.05, 0.4);
    const seat = new THREE.Mesh(seatGeo, chairMaterial);
    seat.position.set(0, 0.42, 0);
    chairGroup.add(seat);
    disposables.push(seatGeo);

    const backGeo = new THREE.BoxGeometry(0.4, 0.4, 0.05);
    const back = new THREE.Mesh(backGeo, chairMaterial);
    back.position.set(0, 0.62, side * 0.18);
    chairGroup.add(back);
    disposables.push(backGeo);

    const chairLegGeo = new THREE.BoxGeometry(0.03, 0.4, 0.03);
    disposables.push(chairLegGeo);
    for (const lx of [-1, 1]) {
      for (const lz of [-1, 1]) {
        const chairLeg = new THREE.Mesh(chairLegGeo, chairMaterial);
        chairLeg.position.set(lx * 0.16, 0.2, lz * 0.16);
        chairGroup.add(chairLeg);
      }
    }

    const chairOutlineGeo = new THREE.BoxGeometry(0.5, 0.9, 0.5);
    const chairOutline = makeOutline(chairOutlineGeo, outlineMaterial, 1.06);
    chairOutline.position.set(0, 0.45, 0);
    chairGroup.add(chairOutline);
    disposables.push(chairOutlineGeo);
    registerDraggable({ group: chairGroup, outline: chairOutline });
  }
}

interface BarRig {
  diffuser: ReturnType<typeof buildTube>;
}

export default function Simulator3D({ bars, pixelsPerBar, frame, barLayout, onMoveBar }: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const barsRef = useRef<BarRig[]>([]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const width = container.clientWidth;
    const height = container.clientHeight;
    const barLength = pixelsPerBar * PIXEL_SPACING;
    const rigWidth = bars * DEFAULT_BAR_SPACING;

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x05050a);

    const camera = new THREE.PerspectiveCamera(45, width / height, 0.1, 100);
    camera.position.set(rigWidth * 0.6, TRIPOD_HEIGHT + barLength * 0.7, rigWidth * 1.3);

    const renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setSize(width, height);
    renderer.setPixelRatio(window.devicePixelRatio);
    container.appendChild(renderer.domElement);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.target.set(0, TRIPOD_HEIGHT + barLength / 2, 0);
    controls.update();

    scene.add(new THREE.HemisphereLight(0x8899aa, 0x0a0a0a, 1.4));
    const keyLight = new THREE.DirectionalLight(0xffffff, 0.5);
    keyLight.position.set(2, 4, 3);
    scene.add(keyLight);

    const ground = new THREE.Mesh(
      new THREE.PlaneGeometry(rigWidth * 3, rigWidth * 3),
      new THREE.MeshStandardMaterial({ color: 0x0a0a12, roughness: 0.9 }),
    );
    ground.rotation.x = -Math.PI / 2;
    scene.add(ground);

    const housingMaterial = new THREE.MeshStandardMaterial({ color: 0x121212, roughness: 0.55, metalness: 0.3 });
    const standMaterial = new THREE.MeshStandardMaterial({ color: 0x1a1a1a, roughness: 0.7, metalness: 0.2 });
    const diffuserMaterial = new THREE.MeshBasicMaterial({ vertexColors: true });
    const outlineMaterial = new THREE.MeshBasicMaterial({ color: 0x5ec8ff, side: THREE.BackSide });

    const barRigs: BarRig[] = [];
    const disposables: Array<{ dispose: () => void }> = [housingMaterial, standMaterial, diffuserMaterial, outlineMaterial];

    // Every bar, table, and chair the mouse can pick up; `hitMeshToIndex` maps
    // the clickable mesh (not the whole group) back to its Draggable entry.
    const draggables: Draggable[] = [];
    const hitMeshToIndex = new Map<THREE.Object3D, number>();

    for (let bar = 0; bar < bars; bar++) {
      const initial = barLayout[bar] ?? { x: (bar - (bars - 1) / 2) * DEFAULT_BAR_SPACING, z: 0, rotation: 0 };
      const group = new THREE.Group();
      group.position.set(initial.x, 0, initial.z);
      group.rotation.y = initial.rotation;
      scene.add(group);

      const baseY = TRIPOD_HEIGHT;

      const hub = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.03, 0.04, 10), standMaterial);
      hub.position.set(0, baseY - 0.02, 0);
      group.add(hub);
      disposables.push(hub.geometry);

      for (let leg = 0; leg < 3; leg++) {
        const angle = (leg / 3) * Math.PI * 2;
        const top = new THREE.Vector3(0, baseY - 0.02, 0);
        const bottom = new THREE.Vector3(Math.cos(angle) * TRIPOD_SPREAD, 0, Math.sin(angle) * TRIPOD_SPREAD);
        const legMesh = makeLeg(top, bottom, standMaterial);
        group.add(legMesh);
        disposables.push(legMesh.geometry);
      }

      const housing = new THREE.Mesh(new THREE.BoxGeometry(BAR_WIDTH, barLength, BAR_DEPTH), housingMaterial);
      housing.position.set(0, baseY + barLength / 2, 0);
      group.add(housing);
      disposables.push(housing.geometry);

      const outlineGeo = new THREE.BoxGeometry(BAR_WIDTH, barLength * 1.02, BAR_DEPTH);
      const outline = makeOutline(outlineGeo, outlineMaterial, 1.3);
      outline.position.copy(housing.position);
      group.add(outline);
      disposables.push(outlineGeo);

      const diffuser = buildTube(DIFFUSER_RADIUS, barLength, pixelsPerBar, diffuserMaterial);
      diffuser.mesh.position.set(0, baseY + barLength / 2, BAR_DEPTH / 2);
      group.add(diffuser.mesh);
      disposables.push(diffuser.geometry);

      barRigs.push({ diffuser });

      const index = draggables.push({ group, outline, onTransform: (x, z, rot) => onMoveBar(bar, x, z, rot) }) - 1;
      hitMeshToIndex.set(housing, index);
    }
    barsRef.current = barRigs;

    addSmashSetup(scene, disposables, outlineMaterial, rigWidth * 0.7 + 1.2, (draggable) => {
      const index = draggables.push(draggable) - 1;
      // The first mesh child (the visible geometry mesh added right after the
      // group itself) is the pick target; every draggable adds exactly one.
      const hitMesh = draggable.group.children.find((child) => child !== draggable.outline && child instanceof THREE.Mesh);
      if (hitMesh) hitMeshToIndex.set(hitMesh, index);
    });

    // --- drag bars/furniture around the floor with the mouse ---
    // The drag plane faces the camera and passes through the click point, so
    // every ray from the camera through the mouse is guaranteed to hit it —
    // unlike a fixed horizontal plane, which a steep upward click can miss entirely.
    const raycaster = new THREE.Raycaster();
    const pointer = new THREE.Vector2();
    const dragPlane = new THREE.Plane();
    const dragOffset = new THREE.Vector3();
    const pickableMeshes = Array.from(hitMeshToIndex.keys());
    let draggingIndex: number | null = null;
    let selectedIndex: number | null = null;

    function select(index: number | null) {
      if (selectedIndex !== null) draggables[selectedIndex].outline.visible = false;
      selectedIndex = index;
      if (selectedIndex !== null) draggables[selectedIndex].outline.visible = true;
    }

    function updatePointer(event: PointerEvent) {
      const rect = renderer.domElement.getBoundingClientRect();
      pointer.x = ((event.clientX - rect.left) / rect.width) * 2 - 1;
      pointer.y = -((event.clientY - rect.top) / rect.height) * 2 + 1;
    }

    function intersectDragPlane(): THREE.Vector3 | null {
      raycaster.setFromCamera(pointer, camera);
      const point = new THREE.Vector3();
      return raycaster.ray.intersectPlane(dragPlane, point) ? point : null;
    }

    function onPointerDown(event: PointerEvent) {
      updatePointer(event);
      raycaster.setFromCamera(pointer, camera);
      const hits = raycaster.intersectObjects(pickableMeshes, false);
      if (hits.length === 0) {
        select(null);
        return;
      }
      const index = hitMeshToIndex.get(hits[0].object);
      if (index === undefined) return;
      const group = draggables[index].group;

      select(index);

      const viewDirection = new THREE.Vector3();
      camera.getWorldDirection(viewDirection);
      dragPlane.setFromNormalAndCoplanarPoint(viewDirection, hits[0].point);

      const dragPoint = intersectDragPlane();
      if (!dragPoint) return;

      draggingIndex = index;
      dragOffset.set(dragPoint.x - group.position.x, 0, dragPoint.z - group.position.z);
      controls.enabled = false;
      try {
        renderer.domElement.setPointerCapture(event.pointerId);
      } catch {
        // pointer capture is a nice-to-have; dragging still works without it
      }
    }

    function onPointerMove(event: PointerEvent) {
      if (draggingIndex === null) return;
      updatePointer(event);
      const dragPoint = intersectDragPlane();
      if (!dragPoint) return;
      const group = draggables[draggingIndex].group;
      group.position.x = dragPoint.x - dragOffset.x;
      group.position.z = dragPoint.z - dragOffset.z;
    }

    function onPointerUp(event: PointerEvent) {
      if (draggingIndex === null) return;
      const draggable = draggables[draggingIndex];
      draggable.onTransform?.(draggable.group.position.x, draggable.group.position.z, draggable.group.rotation.y);
      draggingIndex = null;
      controls.enabled = true;
      try {
        renderer.domElement.releasePointerCapture(event.pointerId);
      } catch {
        // already released, nothing to do
      }
    }

    // Rotate the selected item by a snapped 30° step with A/E. Skipped while
    // typing elsewhere in the UI (e.g. the Art-Net IP field).
    function onKeyDown(event: KeyboardEvent) {
      if (selectedIndex === null) return;
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;

      let direction = 0;
      if (event.key === "a" || event.key === "A") direction = -1;
      else if (event.key === "e" || event.key === "E") direction = 1;
      if (direction === 0) return;

      const draggable = draggables[selectedIndex];
      draggable.group.rotation.y += direction * ROTATE_STEP;
      draggable.onTransform?.(draggable.group.position.x, draggable.group.position.z, draggable.group.rotation.y);
    }

    renderer.domElement.addEventListener("pointerdown", onPointerDown);
    renderer.domElement.addEventListener("pointermove", onPointerMove);
    renderer.domElement.addEventListener("pointerup", onPointerUp);
    window.addEventListener("keydown", onKeyDown);

    let frameId: number;
    const animate = () => {
      controls.update();
      renderer.render(scene, camera);
      frameId = requestAnimationFrame(animate);
    };
    animate();

    const handleResize = () => {
      const w = container.clientWidth;
      const h = container.clientHeight;
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
    };
    window.addEventListener("resize", handleResize);

    return () => {
      cancelAnimationFrame(frameId);
      window.removeEventListener("resize", handleResize);
      renderer.domElement.removeEventListener("pointerdown", onPointerDown);
      renderer.domElement.removeEventListener("pointermove", onPointerMove);
      renderer.domElement.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("keydown", onKeyDown);
      controls.dispose();
      renderer.dispose();
      disposables.forEach((d) => d.dispose());
      container.removeChild(renderer.domElement);
      barsRef.current = [];
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bars, pixelsPerBar]);

  useEffect(() => {
    const barRigs = barsRef.current;
    if (barRigs.length === 0 || frame.length === 0) return;
    const clamp = (v: number) => Math.min(255, v) / 255;

    barRigs.forEach((rig, barIndex) => {
      const baseIndex = barIndex * pixelsPerBar;
      const { colorArray, vertexPixelMap, geometry } = rig.diffuser;
      for (let v = 0; v < vertexPixelMap.length; v++) {
        const pixel = frame[baseIndex + vertexPixelMap[v]];
        if (!pixel) continue;
        colorArray[v * 3] = clamp(pixel.r + pixel.w);
        colorArray[v * 3 + 1] = clamp(pixel.g + pixel.w);
        colorArray[v * 3 + 2] = clamp(pixel.b + pixel.w);
      }
      (geometry.attributes.color as THREE.BufferAttribute).needsUpdate = true;
    });
  }, [frame, pixelsPerBar]);

  return <div ref={containerRef} className="simulator-3d" />;
}
