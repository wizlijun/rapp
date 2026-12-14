// The scene the page holds (project canvas spec §10): what the last set gave it, with every patch since applied. A patch
// removes first, then upserts; what it does not name stays as it was.
import type { CanvasEdge, CanvasNode, Patch, Scene } from './types'

/** What a patch changed: the nodes and edges it named, and the frames whose decoration is to be drawn again. */
export interface Changed {
  nodes: string[]
  edges: string[]
  frames: Set<string>
}

const isFrame = (n: CanvasNode) => n.type === 'group'

export class Store {
  /** In the scene's order; a node a patch adds goes last. */
  nodes = new Map<string, CanvasNode>()
  edges = new Map<string, CanvasEdge>()

  set(scene: Scene): void {
    this.nodes = new Map((scene.nodes ?? []).map((n) => [n.id, n]))
    this.edges = new Map((scene.edges ?? []).map((e) => [e.id, e]))
  }

  /** The nodes inside the frame: those whose rapp.frame is it. */
  members(frameId: string): string[] {
    const out: string[] = []
    for (const n of this.nodes.values()) if (n.rapp?.frame === frameId) out.push(n.id)
    return out
  }

  /** The edges that start or end at the node. */
  edgesOf(nodeId: string): string[] {
    const out: string[] = []
    for (const e of this.edges.values()) if (e.fromNode === nodeId || e.toNode === nodeId) out.push(e.id)
    return out
  }

  apply(p: Patch): Changed {
    const nodes = new Set<string>()
    const edges = new Set<string>()
    const frames = new Set<string>()
    const touch = (n: CanvasNode | undefined) => {
      if (!n) return
      if (isFrame(n)) frames.add(n.id)
      if (n.rapp?.frame) frames.add(n.rapp.frame)
    }
    for (const id of p.remove?.edges ?? []) {
      this.edges.delete(id)
      edges.add(id)
    }
    for (const id of p.remove?.nodes ?? []) {
      touch(this.nodes.get(id))
      this.nodes.delete(id)
      nodes.add(id)
    }
    for (const n of p.upsert?.nodes ?? []) {
      touch(this.nodes.get(n.id))
      touch(n)
      this.nodes.set(n.id, n)
      nodes.add(n.id)
    }
    for (const e of p.upsert?.edges ?? []) {
      this.edges.set(e.id, e)
      edges.add(e.id)
    }
    return { nodes: [...nodes], edges: [...edges], frames }
  }
}
