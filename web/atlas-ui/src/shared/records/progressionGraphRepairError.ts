export class ProgressionGraphRepairError extends Error {
  constructor(readonly reason: "unavailable" | "clearance") {
    super(
      reason === "unavailable"
        ? "Connector repair is unavailable."
        : "These connectors need more clearance.",
    );
  }
}
