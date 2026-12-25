import { useDashboard } from "@/hooks/useDashboard";
import type { ServiceActionState, ServiceId, ServiceStatusDto } from "@/types";

export interface UseServicesResult {
  services: ServiceStatusDto[];
  actions: Record<ServiceId, ServiceActionState>;
  start: (id: ServiceId) => Promise<void>;
  stop: (id: ServiceId) => Promise<void>;
  system: { status: string; label: string; description: string };
}

/** AI 服务 Hook：服务状态 + 启停操作（结果全部来自后端真实返回） */
export function useServices(): UseServicesResult {
  const { serviceList, actions, startService, stopService, system } = useDashboard();
  return {
    services: serviceList,
    actions,
    start: startService,
    stop: stopService,
    system,
  };
}
