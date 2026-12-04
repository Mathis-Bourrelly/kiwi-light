import { useEffect, useRef } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { EffectComposer } from "three/examples/jsm/postprocessing/EffectComposer.js";
import { RenderPass } from "three/examples/jsm/postprocessing/RenderPass.js";
import { UnrealBloomPass } from "three/examples/jsm/postprocessing/UnrealBloomPass.js";

// Raw 0-255 pixel values are the final intended brightness — skip three's
// sRGB/linear reinterpretation so colors aren't reshaped on their way to screen.
THREE.ColorManagement.enabled = false;

type Pixel = { r: number; g: number; b: number; w: number };
/** `y` is a height offset above the floor — 0 sits on its own tripod, > 0
 * stacks it directly on top of whatever's below (docs: 2m fixture = two 1m
 * bars, the second at `y = 1.0`). */
type BarPosition = { x: number; y: number; z: number; rotation: number };

interface RotateKeys {
  left: string;
  right: string;
  up: string;
  down: string;
}

interface RotateEnabled {
  left: boolean;
  right: boolean;
  up: boolean;
  down: boolean;
}

interface Props {
  bars: number;
  pixelsPerBar: number;
  frame: Pixel[];
  barLayout: BarPosition[];
  onMoveBar: (index: number, x: number, y: number, z: number, rotation: number) => void;
  /** KeyboardEvent.code for each camera-orbit direction, rebindable in Settings. */
  rotateKeys: RotateKeys;
  /** Per-direction enable/disable toggle from Settings. */
  rotateEnabled: RotateEnabled;
  /** Enable/disable toggle for the A/E selected-object rotate keys. */
  objectRotateEnabled: boolean;
  /** Bar index selected in the 3D view (click a bar, or via the outliner), null when none/furniture. */
  selectedBar: number | null;
  onSelectBar: (index: number | null) => void;
  /** How much atmosphere to add, 0 (raw, no post-processing) to 1.5. Drives
   * both the bloom pass and the haze around each bar. */
  glow: number;
  /** Bars can be selected but not moved or turned: the Play page shows the
   * rig, the Setup page arranges it. */
  locked?: boolean;
}

// Real hardware bars are 1m long regardless of pixel count, so pixel spacing
// is derived from that fixed length, not the other way around — otherwise
// the bars scale independently of the furniture and everything else that's
// sized in real-world meters (docs section 8: 60px/bar, hardware = 1m).
const BAR_LENGTH_METERS = 1.0;
// A slender aluminum-extrusion cross-section, not a fat 10cm box — a real
// pixel bar housing is closer to 3cm wide than 10cm.
const BAR_WIDTH = 0.035;
const BAR_DEPTH = 0.025;
const DIFFUSER_RADIUS = 0.016;
const RADIAL_SEGMENTS = 10;
const TRIPOD_HEIGHT = 0.3;
// Feet spread ~15cm out from the center pole, topped by a small ~5cm head
// where the bar actually mounts — not the wide, fanned-out stance this had before.
const TRIPOD_SPREAD = 0.15;
const TRIPOD_HEAD_RADIUS = 0.025;
const TRIPOD_HEAD_HEIGHT = 0.05;
const DEFAULT_BAR_SPACING = 0.5;
const ROTATE_STEP = Math.PI / 6; // 30°, snapped rotation increment for a selected bar/prop
const CAMERA_ORBIT_STEP = THREE.MathUtils.degToRad(4); // per keypress (OS key-repeat makes holding it spin continuously)
const CAMERA_POLAR_MIN = 0.08;
const CAMERA_POLAR_MAX = Math.PI - 0.08;
// The haze band is wide enough to read as light spilling into the air around
// the bar, and overhangs its ends so the glow fades out instead of stopping
// on a hard rectangular edge.
const GLOW_WIDTH = 0.34;
const GLOW_OVERHANG = 0.07;
const GLOW_TEXTURE_SIZE = 64;
// Bloom is what sells hot pixels; the haze is a supporting wash, so it scales
// more gently than the slider does.
const BLOOM_STRENGTH = 0.85;
const BLOOM_RADIUS = 0.6;
// High enough that only the LEDs bleed. Dropping it lets the ambient-lit
// floor and furniture bloom too, which washes the whole room out in a flat
// haze instead of reading as light coming off the bars.
const BLOOM_THRESHOLD = 0.5;
const HAZE_STRENGTH = 0.5;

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

/** The falloff mask for a haze band: bright along the bar's axis, fading out
 * sideways like light scattering in air, and fading to nothing past the bar's
 * ends. Baked once into a texture rather than computed in a shader, so the
 * haze can use a stock MeshBasicMaterial. */
function buildGlowMask(): THREE.DataTexture {
  const size = GLOW_TEXTURE_SIZE;
  const data = new Uint8Array(size * size * 4);
  // How far into the overhang the axial fade runs, in UV units.
  const endFade = GLOW_OVERHANG / (BAR_LENGTH_METERS + GLOW_OVERHANG * 2);

  for (let y = 0; y < size; y++) {
    const v = y / (size - 1);
    const ends = THREE.MathUtils.smoothstep(Math.min(v, 1 - v), 0, endFade);
    for (let x = 0; x < size; x++) {
      const across = Math.abs(x / (size - 1) - 0.5) * 2;
      // Cubic sideways falloff: a tight bright core with a long soft skirt,
      // which is how a real beam looks through haze.
      const sideways = Math.pow(Math.max(1 - across, 0), 3);
      const value = Math.round(sideways * ends * 255);
      const offset = (y * size + x) * 4;
      data[offset] = value;
      data[offset + 1] = value;
      data[offset + 2] = value;
      data[offset + 3] = 255;
    }
  }

  const texture = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  texture.minFilter = THREE.LinearFilter;
  texture.magFilter = THREE.LinearFilter;
  texture.needsUpdate = true;
  return texture;
}

/** A camera-facing band of haze along the bar, tinted per pixel from the same
 * frame data as the diffuser, blended additively so overlapping bars pile
 * their light up the way real beams do. */
function buildGlow(barLength: number, pixelsPerBar: number, material: THREE.Material) {
  const geometry = new THREE.PlaneGeometry(GLOW_WIDTH, barLength + GLOW_OVERHANG * 2, 1, pixelsPerBar);
  const positions = geometry.attributes.position;
  const vertexPixelMap = new Int32Array(positions.count);
  for (let v = 0; v < positions.count; v++) {
    // Rows out in the overhang clamp onto the end pixels, so the glow past a
    // bar's tip carries that tip's color.
    vertexPixelMap[v] = pixelIndexForVertexY(positions.getY(v), barLength, pixelsPerBar);
  }
  const colorArray = new Float32Array(positions.count * 3);
  geometry.setAttribute("color", new THREE.BufferAttribute(colorArray, 3));
  const mesh = new THREE.Mesh(geometry, material);
  mesh.renderOrder = 1;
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

// Table/chairs are modeled with their long axis along local Z (screens at
// each Z end, chairs offset along Z), then the whole ensemble is spun 90°
// so that axis runs along world X instead — parallel to the bar row rather
// than poking out toward/away from it.
const SETUP_ROTATION = Math.PI / 2;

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

  // The table's long axis runs along local Z, connecting the two players —
  // screens sit along that same length, one at each end, facing back toward
  // its player. Heights are real-world desk/chair scale (~0.75m desk,
  // ~0.45m seat) so they read consistently against the 1m bars beside them.
  const tableCrossWidth = 0.8;
  const tableLength = 1.7;
  const tableHeight = 0.75;
  const half = tableLength / 2;

  const tableGroup = new THREE.Group();
  tableGroup.position.set(0, 0, setupZ);
  tableGroup.rotation.y = SETUP_ROTATION;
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

  const chairSeatHeight = 0.45;
  const chairBackHeight = 0.42;
  const chairTotalHeight = chairSeatHeight + chairBackHeight;

  for (const side of [-1, 1] as const) {
    // Local offset (0, side*(half+0.35)) rotated 90° with the rest of the
    // ensemble becomes a world-X offset, so the chairs end up flanking the
    // table sideways (parallel to the bar row) instead of fore/aft.
    const chairGroup = new THREE.Group();
    chairGroup.position.set(-side * (half + 0.35), 0, setupZ);
    chairGroup.rotation.y = SETUP_ROTATION;
    scene.add(chairGroup);

    const seatGeo = new THREE.BoxGeometry(0.42, 0.05, 0.42);
    const seat = new THREE.Mesh(seatGeo, chairMaterial);
    seat.position.set(0, chairSeatHeight, 0);
    chairGroup.add(seat);
    disposables.push(seatGeo);

    const backGeo = new THREE.BoxGeometry(0.42, chairBackHeight, 0.05);
    const back = new THREE.Mesh(backGeo, chairMaterial);
    back.position.set(0, chairSeatHeight + chairBackHeight / 2, side * 0.19);
    chairGroup.add(back);
    disposables.push(backGeo);

    const chairLegGeo = new THREE.BoxGeometry(0.03, chairSeatHeight, 0.03);
    disposables.push(chairLegGeo);
    for (const lx of [-1, 1]) {
      for (const lz of [-1, 1]) {
        const chairLeg = new THREE.Mesh(chairLegGeo, chairMaterial);
        chairLeg.position.set(lx * 0.17, chairSeatHeight / 2, lz * 0.17);
        chairGroup.add(chairLeg);
      }
    }

    const chairOutlineGeo = new THREE.BoxGeometry(0.52, chairTotalHeight, 0.52);
    const chairOutline = makeOutline(chairOutlineGeo, outlineMaterial, 1.06);
    chairOutline.position.set(0, chairTotalHeight / 2, 0);
    chairGroup.add(chairOutline);
    disposables.push(chairOutlineGeo);
    registerDraggable({ group: chairGroup, outline: chairOutline });
  }
}

interface BarRig {
  diffuser: ReturnType<typeof buildTube>;
  glow: ReturnType<typeof buildGlow>;
}

/** Live handles for a built bar, so the Properties panel can move/restack it
 * without tearing down and rebuilding the whole scene (which would reset the
 * camera). `stackHeight` is mutable and read by the drag handler so a drag
 * after a Properties-panel restack doesn't fall back to a stale value. */
interface BarMeshRefs {
  group: THREE.Group;
  housing: THREE.Mesh;
  outline: THREE.Mesh;
  diffuserMesh: THREE.Mesh;
  glowMesh: THREE.Mesh;
  standGroup: THREE.Group | null;
  stackHeight: number;
}

export default function Simulator3D({
  bars,
  pixelsPerBar,
  frame,
  barLayout,
  onMoveBar,
  rotateKeys,
  rotateEnabled,
  objectRotateEnabled,
  locked = false,
  selectedBar,
  onSelectBar,
  glow,
}: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const barsRef = useRef<BarRig[]>([]);
  // Read from inside the scene-setup effect's event listener without forcing
  // a full scene rebuild (that effect only depends on [bars, pixelsPerBar]) —
  // changing a setting shouldn't tear down and re-init WebGL.
  const rotateKeysRef = useRef(rotateKeys);
  const rotateEnabledRef = useRef(rotateEnabled);
  const objectRotateEnabledRef = useRef(objectRotateEnabled);
  const lockedRef = useRef(locked);
  lockedRef.current = locked;
  const onSelectBarRef = useRef(onSelectBar);
  // Set by the scene-setup effect below so the outliner (selectedBar prop)
  // can drive selection in the 3D view without forcing a full scene rebuild.
  const applyExternalSelectionRef = useRef<(index: number | null) => void>(() => {});
  // Set by the scene-setup effect so Properties-panel edits (barLayout prop
  // changes) move/restack the existing meshes in place instead of forcing a
  // remount — a remount would reset the camera to its default position.
  const applyBarLayoutRef = useRef<(layout: BarPosition[]) => void>(() => {});
  // Same reason: dragging the Glow slider retunes the bloom pass and haze in
  // place rather than re-initializing WebGL on every step.
  const applyGlowRef = useRef<(amount: number) => void>(() => {});
  const glowRef = useRef(glow);
  useEffect(() => {
    rotateKeysRef.current = rotateKeys;
  }, [rotateKeys]);
  useEffect(() => {
    rotateEnabledRef.current = rotateEnabled;
  }, [rotateEnabled]);
  useEffect(() => {
    objectRotateEnabledRef.current = objectRotateEnabled;
  }, [objectRotateEnabled]);
  useEffect(() => {
    onSelectBarRef.current = onSelectBar;
  }, [onSelectBar]);
  useEffect(() => {
    applyExternalSelectionRef.current(selectedBar);
  }, [selectedBar]);
  useEffect(() => {
    applyBarLayoutRef.current(barLayout);
  }, [barLayout]);
  useEffect(() => {
    glowRef.current = glow;
    applyGlowRef.current(glow);
  }, [glow]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const width = container.clientWidth;
    const height = container.clientHeight;
    const barLength = BAR_LENGTH_METERS;
    const rigWidth = bars * DEFAULT_BAR_SPACING;

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x05050a);

    const camera = new THREE.PerspectiveCamera(45, width / height, 0.1, 100);
    camera.position.set(rigWidth * 0.6, TRIPOD_HEIGHT + barLength * 0.7, rigWidth * 1.3);

    const renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setSize(width, height);
    renderer.setPixelRatio(window.devicePixelRatio);
    container.appendChild(renderer.domElement);

    // Rendering through the composer bypasses the renderer's own multisampled
    // back buffer, so `antialias: true` above stops applying the moment bloom
    // is on — the intermediate target has to ask for the samples itself, or
    // every tripod leg and bar edge goes visibly jagged.
    const samples = Math.min(4, renderer.capabilities.maxSamples);
    const composerTarget = new THREE.WebGLRenderTarget(width, height, { type: THREE.HalfFloatType, samples });

    // Bloom is the last pass, so it blits straight to the screen with no
    // color-space conversion of its own — the raw 0-255 pixel values reach the
    // canvas exactly as they do without post-processing, just with the bleed
    // added on top.
    const composer = new EffectComposer(renderer, composerTarget);
    composer.setPixelRatio(window.devicePixelRatio);
    composer.setSize(width, height);
    composer.addPass(new RenderPass(scene, camera));
    const bloomPass = new UnrealBloomPass(
      new THREE.Vector2(width, height),
      BLOOM_STRENGTH,
      BLOOM_RADIUS,
      BLOOM_THRESHOLD,
    );
    composer.addPass(bloomPass);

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

    // Additive so crossing beams add up instead of occluding each other, and
    // depth-write off so the bands don't carve holes in one another. `opacity`
    // is the live intensity knob the Glow slider turns.
    const glowMask = buildGlowMask();
    const glowMaterial = new THREE.MeshBasicMaterial({
      vertexColors: true,
      alphaMap: glowMask,
      transparent: true,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
      side: THREE.DoubleSide,
      opacity: 0,
    });

    const barRigs: BarRig[] = [];
    const disposables: Array<{ dispose: () => void }> = [
      housingMaterial,
      standMaterial,
      diffuserMaterial,
      outlineMaterial,
      glowMaterial,
      glowMask,
    ];

    // Every bar, table, and chair the mouse can pick up; `hitMeshToIndex` maps
    // the clickable mesh (not the whole group) back to its Draggable entry.
    const draggables: Draggable[] = [];
    const hitMeshToIndex = new Map<THREE.Object3D, number>();
    const barMeshRefs: BarMeshRefs[] = [];

    // A bar stacked on another (y > 0) rests on the bar below it, not the
    // floor — skip its own ground tripod so two 1m bars read as one 2m
    // column on a single stand, not two stands with one floating in the air.
    function buildStand(baseY: number): THREE.Group {
      const standGroup = new THREE.Group();
      const hub = new THREE.Mesh(
        new THREE.CylinderGeometry(TRIPOD_HEAD_RADIUS, TRIPOD_HEAD_RADIUS, TRIPOD_HEAD_HEIGHT, 10),
        standMaterial,
      );
      hub.position.set(0, baseY - TRIPOD_HEAD_HEIGHT / 2, 0);
      standGroup.add(hub);

      for (let leg = 0; leg < 3; leg++) {
        const angle = (leg / 3) * Math.PI * 2;
        const top = new THREE.Vector3(0, baseY - TRIPOD_HEAD_HEIGHT / 2, 0);
        const bottom = new THREE.Vector3(Math.cos(angle) * TRIPOD_SPREAD, 0, Math.sin(angle) * TRIPOD_SPREAD);
        const legMesh = makeLeg(top, bottom, standMaterial);
        standGroup.add(legMesh);
      }
      return standGroup;
    }

    function disposeStand(standGroup: THREE.Group) {
      standGroup.traverse((obj) => {
        if (obj instanceof THREE.Mesh) obj.geometry.dispose();
      });
    }

    for (let bar = 0; bar < bars; bar++) {
      const initial = barLayout[bar] ?? { x: (bar - (bars - 1) / 2) * DEFAULT_BAR_SPACING, y: 0, z: 0, rotation: 0 };
      const stackHeight = initial.y ?? 0;
      const group = new THREE.Group();
      group.position.set(initial.x, 0, initial.z);
      group.rotation.y = initial.rotation;
      scene.add(group);

      const baseY = TRIPOD_HEIGHT + stackHeight;
      const hasOwnStand = stackHeight <= 0.001;
      const standGroup = hasOwnStand ? buildStand(baseY) : null;
      if (standGroup) group.add(standGroup);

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

      const glowBand = buildGlow(barLength, pixelsPerBar, glowMaterial);
      glowBand.mesh.position.set(0, baseY + barLength / 2, BAR_DEPTH / 2);
      group.add(glowBand.mesh);
      disposables.push(glowBand.geometry);

      barRigs.push({ diffuser, glow: glowBand });

      const refs: BarMeshRefs = {
        group,
        housing,
        outline,
        diffuserMesh: diffuser.mesh,
        glowMesh: glowBand.mesh,
        standGroup,
        stackHeight,
      };
      barMeshRefs.push(refs);

      const index =
        draggables.push({ group, outline, onTransform: (x, z, rot) => onMoveBar(bar, x, refs.stackHeight, z, rot) }) -
        1;
      hitMeshToIndex.set(housing, index);
    }
    barsRef.current = barRigs;

    // Moves/restacks bars already in the scene to match a new barLayout
    // (Properties-panel edits), without rebuilding the scene/camera.
    applyBarLayoutRef.current = (layout) => {
      layout.forEach((pos, index) => {
        const refs = barMeshRefs[index];
        if (!refs) return;
        refs.group.position.set(pos.x, 0, pos.z);
        refs.group.rotation.y = pos.rotation;

        const nextStack = pos.y ?? 0;
        if (Math.abs(nextStack - refs.stackHeight) < 0.0005) return;
        refs.stackHeight = nextStack;

        const baseY = TRIPOD_HEIGHT + nextStack;
        refs.housing.position.y = baseY + barLength / 2;
        refs.outline.position.copy(refs.housing.position);
        refs.diffuserMesh.position.y = baseY + barLength / 2;
        refs.glowMesh.position.y = baseY + barLength / 2;

        if (refs.standGroup) {
          refs.group.remove(refs.standGroup);
          disposeStand(refs.standGroup);
          refs.standGroup = null;
        }
        if (nextStack <= 0.001) {
          refs.standGroup = buildStand(baseY);
          refs.group.add(refs.standGroup);
        }
      });
    };

    // At 0 the view is the plain raw render: no bloom pass, no haze geometry
    // drawn at all — the honest "what the pixels actually are" mode.
    applyGlowRef.current = (amount) => {
      bloomPass.enabled = amount > 0;
      bloomPass.strength = BLOOM_STRENGTH * amount;
      glowMaterial.opacity = HAZE_STRENGTH * amount;
      for (const rig of barRigs) rig.glow.mesh.visible = amount > 0;
    };
    applyGlowRef.current(glowRef.current);

    addSmashSetup(scene, disposables, outlineMaterial, rigWidth * 0.4 + 0.9, (draggable) => {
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

    function select(index: number | null, notify = true) {
      if (selectedIndex !== null) draggables[selectedIndex].outline.visible = false;
      selectedIndex = index;
      if (selectedIndex !== null) draggables[selectedIndex].outline.visible = true;
      if (notify) onSelectBarRef.current(index !== null && index < bars ? index : null);
    }

    // Lets the outliner (selectedBar prop, outside this effect) drive the
    // same selection without re-notifying itself back — avoids a feedback loop.
    applyExternalSelectionRef.current = (index) => {
      if (index === selectedIndex) return;
      select(index, false);
    };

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
      if (lockedRef.current) return;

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

    // Orbits the camera around `controls.target` by a fixed step, the same
    // spherical math OrbitControls itself uses for a mouse drag.
    function orbitCamera(azimuthDelta: number, polarDelta: number) {
      const offset = new THREE.Vector3().subVectors(camera.position, controls.target);
      const spherical = new THREE.Spherical().setFromVector3(offset);
      spherical.theta += azimuthDelta;
      spherical.phi = THREE.MathUtils.clamp(spherical.phi + polarDelta, CAMERA_POLAR_MIN, CAMERA_POLAR_MAX);
      offset.setFromSpherical(spherical);
      camera.position.copy(controls.target).add(offset);
      controls.update();
    }

    // Two independent keyboard controls, each individually toggleable in
    // Settings, both skipped while typing elsewhere in the UI (e.g. the
    // Art-Net IP field):
    //  - Rebindable direction keys (default arrows): orbit the camera.
    //  - A/E: rotate the selected bar/prop by a snapped 30° step.
    function onKeyDown(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;

      const keys = rotateKeysRef.current;
      const enabled = rotateEnabledRef.current;
      switch (event.code) {
        case keys.left:
          if (!enabled.left) return;
          event.preventDefault();
          orbitCamera(-CAMERA_ORBIT_STEP, 0);
          return;
        case keys.right:
          if (!enabled.right) return;
          event.preventDefault();
          orbitCamera(CAMERA_ORBIT_STEP, 0);
          return;
        case keys.up:
          if (!enabled.up) return;
          event.preventDefault();
          orbitCamera(0, -CAMERA_ORBIT_STEP);
          return;
        case keys.down:
          if (!enabled.down) return;
          event.preventDefault();
          orbitCamera(0, CAMERA_ORBIT_STEP);
          return;
      }

      if (!objectRotateEnabledRef.current || lockedRef.current) return;
      if (selectedIndex === null) return;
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

    // The haze band is a flat plane, so it has to be turned to face the camera
    // every frame — but only around the bar's own axis, so it stays a vertical
    // band standing alongside the bar rather than tipping over toward a camera
    // looking down at the rig.
    const cameraLocal = new THREE.Vector3();
    function faceHazeBandsAtCamera() {
      for (const refs of barMeshRefs) {
        cameraLocal.copy(camera.position);
        refs.group.worldToLocal(cameraLocal);
        refs.glowMesh.rotation.y = Math.atan2(
          cameraLocal.x - refs.glowMesh.position.x,
          cameraLocal.z - refs.glowMesh.position.z,
        );
      }
    }

    let frameId: number;
    const animate = () => {
      controls.update();
      if (glowRef.current > 0) {
        faceHazeBandsAtCamera();
        composer.render();
      } else {
        renderer.render(scene, camera);
      }
      frameId = requestAnimationFrame(animate);
    };
    animate();

    const handleResize = () => {
      const w = container.clientWidth;
      const h = container.clientHeight;
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
      composer.setSize(w, h);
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
      composer.dispose();
      composerTarget.dispose();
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

    function paint(
      target: { colorArray: Float32Array; vertexPixelMap: Int32Array; geometry: THREE.BufferGeometry },
      baseIndex: number,
    ) {
      const { colorArray, vertexPixelMap, geometry } = target;
      for (let v = 0; v < vertexPixelMap.length; v++) {
        const pixel = frame[baseIndex + vertexPixelMap[v]];
        if (!pixel) continue;
        colorArray[v * 3] = clamp(pixel.r + pixel.w);
        colorArray[v * 3 + 1] = clamp(pixel.g + pixel.w);
        colorArray[v * 3 + 2] = clamp(pixel.b + pixel.w);
      }
      (geometry.attributes.color as THREE.BufferAttribute).needsUpdate = true;
    }

    barRigs.forEach((rig, barIndex) => {
      const baseIndex = barIndex * pixelsPerBar;
      paint(rig.diffuser, baseIndex);
      paint(rig.glow, baseIndex);
    });
  }, [frame, pixelsPerBar]);

  return <div ref={containerRef} className="simulator-3d" />;
}
