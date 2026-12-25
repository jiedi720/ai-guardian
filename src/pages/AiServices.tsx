import { Info } from "lucide-react";

import { PageHeader } from "@/components/layout/PageHeader";
import { ServiceDetail } from "@/components/services/ServiceDetail";
import { useDashboard } from "@/hooks/useDashboard";
import { useServices } from "@/hooks/useServices";

/** AI Services 页面：Qwen4 与 ComfyUI 统一布局的独立详情 + 真实启停 */
export function AiServices() {
  const { services, actions, start, stop } = useServices();
  const { t } = useDashboard();

  return (
    <>
      <PageHeader title={t("services.title")} description={t("services.desc")} />

      <div className="space-y-3.5">
        <div className="surface-2 flex items-start gap-2.5 rounded-xl px-4 py-2.5 text-[12px] leading-relaxed text-ink-2">
          <Info className="mt-0.5 size-3.5 shrink-0 text-[var(--accent)]" />
          <span>{t("services.info")}</span>
        </div>

        {services.map((svc, i) => (
          <ServiceDetail
            key={svc.id}
            service={svc}
            action={actions[svc.id]}
            delay={i * 0.05}
            onStart={() => void start(svc.id)}
            onStop={() => void stop(svc.id)}
          />
        ))}
      </div>
    </>
  );
}
