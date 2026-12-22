/// Off-main-thread ELK.js hierarchical layout worker with connected-component
/// partitioning for responsive Workflow canvas layouts.
import ELK from "elkjs/lib/elk.bundled.js";

const elk = new ELK();

interface LayoutNodeInput {
  id: string;
  width: number;
  height: number;
}

interface LayoutEdgeInput {
  id: string;
  source: string;
  target: string;
}

interface LayoutRequest {
  requestId: number;
  nodes: LayoutNodeInput[];
  edges: LayoutEdgeInput[];
}

self.onmessage = async (event: MessageEvent<LayoutRequest>) => {
  const { requestId, nodes, edges } = event.data;
  if (nodes.length === 0) {
    self.postMessage({ requestId, positions: {} });
    return;
  }

  // Build adjacency map for connected-component partitioning.
  const adj = new Map<string, Set<string>>();
  for (const n of nodes) adj.set(n.id, new Set());
  for (const e of edges) {
    adj.get(e.source)?.add(e.target);
    adj.get(e.target)?.add(e.source);
  }

  const visited = new Set<string>();
  const components: LayoutNodeInput[][] = [];
  const nodeById = new Map(nodes.map((n) => [n.id, n]));

  for (const n of nodes) {
    if (visited.has(n.id)) continue;
    const comp: LayoutNodeInput[] = [];
    const stack = [n.id];
    visited.add(n.id);
    while (stack.length > 0) {
      const cur = stack.pop()!;
      const item = nodeById.get(cur);
      if (item) comp.push(item);
      for (const next of adj.get(cur) ?? []) {
        if (!visited.has(next)) {
          visited.add(next);
          stack.push(next);
        }
      }
    }
    components.push(comp);
  }

  const positions: Record<string, { x: number; y: number }> = {};
  let yOffset = 0;

  for (const comp of components) {
    const compIds = new Set(comp.map((n) => n.id));
    const compEdges = edges.filter((e) => compIds.has(e.source) && compIds.has(e.target));
    try {
      const result = await elk.layout({
        id: "root",
        layoutOptions: {
          "elk.algorithm": "layered",
          "elk.direction": "RIGHT",
          "elk.spacing.nodeNode": "28",
          "elk.layered.spacing.nodeNodeBetweenLayers": "64",
        },
        children: comp.map((n) => ({ id: n.id, width: n.width, height: n.height })),
        edges: compEdges.map((e) => ({
          id: e.id,
          sources: [e.source],
          targets: [e.target],
        })),
      });
      let maxY = 0;
      for (const child of result.children ?? []) {
        const x = child.x ?? 0;
        const y = (child.y ?? 0) + yOffset;
        positions[child.id] = { x, y };
        maxY = Math.max(maxY, (child.y ?? 0) + (child.height ?? 64));
      }
      yOffset += maxY + 48;
    } catch {
      // Deterministic grid fallback if ELK fails on an edge case.
      comp.forEach((n, idx) => {
        positions[n.id] = { x: (idx % 4) * 230, y: yOffset + Math.floor(idx / 4) * 90 };
      });
      yOffset += Math.ceil(comp.length / 4) * 90 + 48;
    }
  }

  self.postMessage({ requestId, positions });
};
