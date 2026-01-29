import type {
  DiagramData,
  EdgeStyleUpdate,
  LayoutUpdate,
  NodeStyleUpdate,
  StyleUpdate,
} from "./types";

const DEFAULT_BACKGROUND = "white";
const SOURCE_STORAGE_KEY = "oxdraw:source";
const SOURCE_PATH_KEY = "oxdraw:sourcePath";
const DEFAULT_SOURCE = `graph TD
  A[Start] --> B{Is it working?}
  B -->|Yes| C[Great!]
  B -->|No| D[Debug]
  D --> B
`;

type WasmModule = {
  default: (
    input?:
      | RequestInfo
      | URL
      | Response
      | BufferSource
      | WebAssembly.Module
  ) => Promise<unknown>;
  WasmEngine: new (source: string) => WasmEngineInstance;
};

type WasmEngineInstance = {
  setSource: (source: string) => void;
  setSourcePath: (sourcePath: string) => void;
  getSource: () => string;
  computePayload: (background: string) => DiagramData;
  updateLayout: (update: LayoutUpdate) => void;
  updateStyle: (update: StyleUpdate) => void;
  deleteNode: (nodeId: string) => boolean;
  deleteEdge: (edgeId: string) => boolean;
};

let wasmModulePromise: Promise<WasmModule> | null = null;
let wasmInitPromise: Promise<unknown> | null = null;
let enginePromise: Promise<WasmEngineInstance> | null = null;

function loadStoredValue(key: string): string | null {
  if (typeof window === "undefined") {
    return null;
  }
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function setStoredValue(key: string, value: string): void {
  if (typeof window === "undefined") {
    return;
  }
  try {
    window.localStorage.setItem(key, value);
  } catch {
    return;
  }
}

async function loadWasmModule(): Promise<WasmModule> {
  if (!wasmModulePromise) {
    wasmModulePromise = import("../wasm/oxdraw.js") as Promise<WasmModule>;
  }
  const module = await wasmModulePromise;
  if (!wasmInitPromise) {
    wasmInitPromise = module.default();
  }
  await wasmInitPromise;
  return module;
}

async function getEngine(): Promise<WasmEngineInstance> {
  if (!enginePromise) {
    enginePromise = (async () => {
      const module = await loadWasmModule();
      const storedSource = loadStoredValue(SOURCE_STORAGE_KEY);
      const source = storedSource ?? DEFAULT_SOURCE;
      let engine: WasmEngineInstance;
      try {
        engine = new module.WasmEngine(source);
      } catch (err) {
        engine = new module.WasmEngine(DEFAULT_SOURCE);
      }
      const storedPath = loadStoredValue(SOURCE_PATH_KEY);
      if (storedPath) {
        engine.setSourcePath(storedPath);
      }
      return engine;
    })();
  }
  return enginePromise;
}

function toError(err: unknown): Error {
  return err instanceof Error ? err : new Error(String(err));
}

function persistEngine(engine: WasmEngineInstance): void {
  try {
    const source = engine.getSource();
    setStoredValue(SOURCE_STORAGE_KEY, source);
  } catch {
    return;
  }
}

export async function fetchDiagram(): Promise<DiagramData> {
  try {
    const engine = await getEngine();
    const payload = engine.computePayload(DEFAULT_BACKGROUND);
    persistEngine(engine);
    return payload;
  } catch (err) {
    throw toError(err);
  }
}

export async function updateLayout(update: LayoutUpdate): Promise<void> {
  try {
    const engine = await getEngine();
    engine.updateLayout(update);
    persistEngine(engine);
  } catch (err) {
    throw toError(err);
  }
}

export async function updateSource(source: string): Promise<void> {
  try {
    const engine = await getEngine();
    engine.setSource(source);
    persistEngine(engine);
  } catch (err) {
    throw toError(err);
  }
}

export async function updateStyle(update: StyleUpdate): Promise<void> {
  try {
    const engine = await getEngine();
    const normalized = normalizeStyleUpdate(update);
    if (!normalized) {
      return;
    }
    engine.updateStyle(normalized);
    persistEngine(engine);
  } catch (err) {
    throw toError(err);
  }
}

export async function deleteNode(nodeId: string): Promise<void> {
  try {
    const engine = await getEngine();
    const removed = engine.deleteNode(nodeId);
    if (!removed) {
      throw new Error(`Node '${nodeId}' not found`);
    }
    persistEngine(engine);
  } catch (err) {
    throw toError(err);
  }
}

export async function deleteEdge(edgeId: string): Promise<void> {
  try {
    const engine = await getEngine();
    const removed = engine.deleteEdge(edgeId);
    if (!removed) {
      throw new Error(`Edge '${edgeId}' not found`);
    }
    persistEngine(engine);
  } catch (err) {
    throw toError(err);
  }
}

function normalizeStyleUpdate(update: StyleUpdate): StyleUpdate | null {
  const nodeStyles: Record<string, NodeStyleUpdate | null> = {};
  const edgeStyles: Record<string, EdgeStyleUpdate | null> = {};

  for (const [id, value] of Object.entries(update.nodeStyles ?? {})) {
    const normalized = normalizeNodeStyle(value);
    if (normalized !== undefined) {
      nodeStyles[id] = normalized;
    }
  }

  for (const [id, value] of Object.entries(update.edgeStyles ?? {})) {
    const normalized = normalizeEdgeStyle(value);
    if (normalized !== undefined) {
      edgeStyles[id] = normalized;
    }
  }

  if (Object.keys(nodeStyles).length === 0 && Object.keys(edgeStyles).length === 0) {
    return null;
  }

  return {
    nodeStyles: Object.keys(nodeStyles).length > 0 ? nodeStyles : undefined,
    edgeStyles: Object.keys(edgeStyles).length > 0 ? edgeStyles : undefined,
  };
}

function normalizeNodeStyle(
  style: NodeStyleUpdate | null | undefined
): NodeStyleUpdate | null | undefined {
  if (style === null) {
    return null;
  }
  if (style === undefined) {
    return undefined;
  }

  const patch: NodeStyleUpdate = {};
  if (style.fill !== undefined) {
    patch.fill = style.fill;
  }
  if (style.stroke !== undefined) {
    patch.stroke = style.stroke;
  }
  if (style.text !== undefined) {
    patch.text = style.text;
  }

  return Object.keys(patch).length > 0 ? patch : undefined;
}

function normalizeEdgeStyle(
  style: EdgeStyleUpdate | null | undefined
): EdgeStyleUpdate | null | undefined {
  if (style === null) {
    return null;
  }
  if (style === undefined) {
    return undefined;
  }

  const patch: EdgeStyleUpdate = {};
  if (style.line !== undefined) {
    patch.line = style.line;
  }
  if (style.color !== undefined) {
    patch.color = style.color;
  }
  if (style.arrow !== undefined) {
    patch.arrow = style.arrow;
  }

  return Object.keys(patch).length > 0 ? patch : undefined;
}
