import { useApp } from "@/app/appStore";
import { Card, CardHeader } from "@/components/ui/misc";

/** Interim Settings › Data (export/backup/restore arrive in Phase 7). */
export function DataSection() {
  const boot = useApp((s) => s.boot)!;
  return (
    <Card>
      <CardHeader title="Data & backup" />
      <div className="p-5 text-callout text-fg-secondary">
        Your data is stored in <code className="break-all font-mono text-caption text-fg">{boot.dataDir}</code>.
      </div>
    </Card>
  );
}
