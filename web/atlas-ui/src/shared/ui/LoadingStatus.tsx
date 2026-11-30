import { Spin } from "antd";
import { useEffect, useState } from "react";

export const loadingFeedbackDelay = 500;

export function useDelayedLoading(loading: boolean, request?: object | null) {
  const [status, setStatus] = useState({ loading, request, visible: false });
  const current = status.loading === loading && status.request === request;
  if (!current) setStatus({ loading, request, visible: false });
  useEffect(() => {
    if (!loading) return;
    const timer = setTimeout(
      () => setStatus({ loading, request, visible: true }),
      loadingFeedbackDelay,
    );
    return () => clearTimeout(timer);
  }, [loading, request]);
  return current && status.visible;
}

/** Mount only while loading. Reserve the slot, but delay the entire announcement. */
export function LoadingStatus({
  label,
  className,
  showLabel = true,
}: {
  label: string;
  className?: string;
  showLabel?: boolean;
}) {
  const visible = useDelayedLoading(true);
  return (
    <div
      className={className}
      role={visible ? "status" : undefined}
      aria-label={visible ? label : undefined}
      style={{ visibility: visible ? undefined : "hidden" }}
    >
      <Spin size="small" />
      {showLabel && " "}
      <span className={showLabel ? undefined : "sr-only"}>{label}</span>
    </div>
  );
}
