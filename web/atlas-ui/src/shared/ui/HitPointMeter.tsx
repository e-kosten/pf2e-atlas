export function HitPointMeter({
  current,
  maximum,
  temporary = 0,
}: {
  current?: number;
  maximum?: number;
  temporary?: number;
}) {
  if (current === undefined || maximum === undefined) return null;
  const missing = Math.max(0, maximum - current);
  const total = Math.max(maximum, current + missing + temporary);
  const percent = (value: number) =>
    total > 0 ? Math.min(100, Math.max(0, (value / total) * 100)) : 0;
  const ratio = maximum > 0 ? current / maximum : 1;
  const currentClass =
    ratio <= 0.25 ? "critical" : ratio <= 0.5 ? "bloodied" : undefined;
  const currentPercent = percent(current);
  const tempPercent = percent(temporary);
  return (
    <div
      className="encounter-hp-meter"
      role="img"
      aria-label={`HP remaining: ${current}/${maximum}${temporary > 0 ? ` +${temporary}` : ""}`}
    >
      <span
        className={`encounter-hp-meter__current${currentClass ? ` encounter-hp-meter__current--${currentClass}` : ""}`}
        style={{ width: `${currentPercent}%` }}
      />
      {temporary > 0 && (
        <span
          className="encounter-hp-meter__temporary"
          style={{ left: `${currentPercent}%`, width: `${tempPercent}%` }}
        />
      )}
      {missing > 0 && (
        <span
          className="encounter-hp-meter__missing"
          style={{
            left: `${currentPercent + tempPercent}%`,
            width: `${percent(missing)}%`,
          }}
        />
      )}
    </div>
  );
}
