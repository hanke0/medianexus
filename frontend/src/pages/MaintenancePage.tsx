import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Navigate } from "react-router-dom";
import { useToast } from "@/components/Toast";
import { ApiError, endpoints, type MaintenanceRunResult } from "@/lib/api";
import { getUser, isAdmin } from "@/lib/auth";
import styles from "./MaintenancePage.module.css";

export function MaintenancePage() {
  const user = getUser();
  const allowed = isAdmin(user);
  const queryClient = useQueryClient();
  const { showToast } = useToast();
  const [lastResult, setLastResult] = useState<MaintenanceRunResult | null>(null);

  const toolsQuery = useQuery({
    queryKey: ["maintenance-tools"],
    queryFn: endpoints.maintenanceTools,
    enabled: allowed,
  });

  const jobsQuery = useQuery({
    queryKey: ["maintenance-jobs"],
    queryFn: endpoints.maintenanceJobs,
    enabled: allowed,
    refetchInterval: (query) =>
      query.state.data?.some((j) => j.status === "running") ? 2000 : false,
  });

  // Tools seen running, so a later poll showing them finished triggers one notification.
  const runningTools = useRef(new Set<string>());

  useEffect(() => {
    for (const job of jobsQuery.data ?? []) {
      if (job.status === "running") {
        runningTools.current.add(job.tool);
        continue;
      }
      if (!runningTools.current.delete(job.tool)) continue;
      if (job.status === "succeeded" && job.result) {
        setLastResult(job.result);
        showToast(job.result.message, job.result.ok ? "ok" : "error");
      } else {
        setLastResult(null);
        showToast(job.error ?? "执行失败", "error");
      }
      queryClient.invalidateQueries({ queryKey: ["library-items"] });
      queryClient.invalidateQueries({ queryKey: ["tracks"] });
    }
  }, [jobsQuery.data, queryClient, showToast]);

  const runMutation = useMutation({
    mutationFn: (tool: string) => endpoints.runMaintenance(tool),
    onSuccess: (job) => {
      runningTools.current.add(job.tool);
      showToast("已开始在后台执行", "ok");
      queryClient.invalidateQueries({ queryKey: ["maintenance-jobs"] });
    },
    onError: (err: unknown) => {
      showToast(err instanceof ApiError ? err.message : "执行失败", "error");
      queryClient.invalidateQueries({ queryKey: ["maintenance-jobs"] });
    },
  });

  const isRunning = (tool: string) =>
    (runMutation.isPending && runMutation.variables === tool) ||
    (jobsQuery.data ?? []).some((j) => j.tool === tool && j.status === "running");

  if (!allowed) {
    return <Navigate to="/" replace />;
  }

  return (
    <div className={styles.page}>
      <div className={styles.tools}>
        {(toolsQuery.data ?? []).map((tool) => (
          <article key={tool.id} className={styles.card}>
            <h3>{tool.name}</h3>
            <p>{tool.description}</p>
            <button
              type="button"
              className="btn"
              disabled={isRunning(tool.id)}
              onClick={() => runMutation.mutate(tool.id)}
            >
              {isRunning(tool.id) ? "执行中…" : "运行"}
            </button>
          </article>
        ))}
      </div>

      {lastResult && lastResult.details.length > 0 && (
        <div className={styles.result}>
          <ul>
            {lastResult.details.map((d) => (
              <li key={d}>{d}</li>
            ))}
          </ul>
          {lastResult.count != null && <p>数量：{lastResult.count}</p>}
        </div>
      )}
    </div>
  );
}
