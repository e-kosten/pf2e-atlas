import { AvoidLib } from "libavoid-js";
import {
  compactPoints,
  hitsBox,
  port,
  type Box,
  type GraphLayout,
  type ProgressionEdge,
  type Side,
} from "./progressionGraphLayout";

const obstacleBuffer = 3;
const portStub = obstacleBuffer + 0.5;
const arrowLanding = 20;
const sides: Side[] = ["up", "left", "right", "down"];
let ready: Promise<void> | undefined;

export async function routeLibavoidCandidates(layout: GraphLayout) {
  try {
    await (ready ??= AvoidLib.load());
  } catch (error) {
    ready = undefined;
    throw error;
  }
  return routeFrame(layout);
}

function routeFrame(layout: GraphLayout): ProgressionEdge[] {
  const Avoid = AvoidLib.getInstance();
  const router = new Avoid.Router(Avoid.RouterFlag.OrthogonalRouting);
  const boxes = new Map(
    layout.nodes.map(({ id, position, size }) => [id, { ...position, ...size }]),
  );
  try {
    router.setRoutingParameter(
      Avoid.RoutingParameter.shapeBufferDistance,
      obstacleBuffer,
    );
    router.setRoutingParameter(Avoid.RoutingParameter.segmentPenalty, 35);
    router.setRoutingParameter(Avoid.RoutingParameter.crossingPenalty, 100);
    for (const box of boxes.values()) router.addShape(box);

    const connectors = [];
    for (const edge of layout.edges) {
      const source = boxes.get(edge.source)!;
      const target = boxes.get(edge.target)!;
      const [start, exit] = port(source, edge.sourceHandle ?? "down", 0, portStub);
      const targetSide = edge.targetHandle ?? "up";
      const obstacles = [...boxes].flatMap(([id, box]) =>
        id === edge.source || id === edge.target ? [] : [box],
      );
      const landing = chooseLanding(edge, target, targetSide, [...obstacles, source]);
      if (!landing) continue;
      const { side, end, entry } = landing;
      const connector = router.addConnector(exit, entry);
      connectors.push({ edge, side, start, end, obstacles, connector });
    }

    router.processTransaction();
    const edges: ProgressionEdge[] = [];
    for (const { edge, side, start, end, obstacles, connector } of connectors) {
      if (!connector.hasValidRoute()) continue;
      const route = compactPoints([start, ...connector.displayRoute(), end]);
      if (
        route.length < 2 ||
        route
          .slice(1)
          .some(
            (next, index) => next.x !== route[index].x && next.y !== route[index].y,
          ) ||
        obstacles.some((box) => hitsBox(route, box, 0))
      ) {
        continue;
      }
      const beforeEnd = route[route.length - 2];
      if (
        edge.arrow &&
        Math.hypot(beforeEnd.x - end.x, beforeEnd.y - end.y) < arrowLanding
      )
        continue;
      edges.push({ ...edge, targetHandle: side, data: { ...edge.data, route } });
    }
    return edges;
  } finally {
    router.delete();
  }
}

function chooseLanding(
  edge: ProgressionEdge,
  target: Box,
  preferred: Side,
  obstacles: Box[],
) {
  const approach = edge.arrow ? arrowLanding : portStub;
  for (const side of new Set(edge.arrow ? [preferred, ...sides] : [preferred])) {
    const [end, entry] = port(target, side, edge.data?.targetOffset, approach);
    if (!obstacles.some((box) => hitsBox([end, entry], box, 0))) {
      return { side, end, entry };
    }
  }
}
