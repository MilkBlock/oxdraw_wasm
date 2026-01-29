declare module "*oxdraw.js" {
  const init: (
    input?:
      | RequestInfo
      | URL
      | Response
      | BufferSource
      | WebAssembly.Module
  ) => Promise<unknown>;
  export default init;

  export class WasmEngine {
    constructor(source: string);
    setSource(source: string): void;
    setSourcePath(sourcePath: string): void;
    getSource(): string;
    computePayload(background: string): unknown;
    updateLayout(update: unknown): void;
    updateStyle(update: unknown): void;
    deleteNode(nodeId: string): boolean;
    deleteEdge(edgeId: string): boolean;
  }
}
