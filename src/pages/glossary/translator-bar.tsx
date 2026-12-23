import { BookCheck, BookX, TriangleAlert } from "lucide-react";
import { describeService, joinWords, useConnection, useProvider } from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { useBackend } from "@/stores/backend";
import { navigate } from "@/stores/router";
import { useSection } from "@/stores/settings";

/** Whether the chosen translator takes the glossary into account, and what helps when it does not. */
export function useGlossaryTranslator() {
  const [{ service }] = useSection("translation");
  const connection = useConnection(service.connectionId);
  const provider = useProvider(connection?.kind);
  const providers = useBackend((backend) => backend.providers);
  const descriptor = describeService(provider, "translation");
  return {
    name: connection?.name ?? "The translator",
    // A provider that LINGUA does not know is no reason for a warning.
    supported: descriptor?.capabilities.glossary ?? true,
    others: providers.filter((other) => describeService(other, "translation")?.capabilities.glossary).map((other) => other.name),
  };
}

/** Says in one sentence who uses the glossary, with the switch for all entries. */
export function TranslatorBar() {
  const [{ useGlossary: used }, setTranslation] = useSection("translation");
  const { name, supported, others } = useGlossaryTranslator();
  const Icon = !supported ? TriangleAlert : used ? BookCheck : BookX;
  return (
    <div className="flex min-h-13 shrink-0 items-center gap-3 rounded-lg border border-line bg-surface py-2 pr-4 pl-4 shadow-panel">
      <Icon className={supported ? "size-4.5 shrink-0 text-ink-2" : "size-4.5 shrink-0 text-warning"} aria-hidden />
      <p className="min-w-0 flex-1 text-pretty">
        {!supported ? (
          <>
            <span className="font-medium">{name} cannot use a glossary, so these entries have no effect.</span>{" "}
            {others.length > 0 && <span className="text-ink-2">It works with {joinWords(others, "or")}.</span>}
          </>
        ) : used ? (
          <>
            <span className="font-medium">{name} translates with your glossary.</span>{" "}
            <span className="text-ink-2">A change counts from the next line on.</span>
          </>
        ) : (
          <>
            <span className="font-medium">The glossary is switched off.</span>{" "}
            <span className="text-ink-2">{name} translates every word on its own.</span>
          </>
        )}
      </p>
      {supported ? (
        <Switch label="Use the glossary" checked={used} onChange={(next) => void setTranslation({ useGlossary: next })} />
      ) : (
        <Button size="sm" onClick={() => navigate({ page: "settings", section: "translation" })}>
          Change translator
        </Button>
      )}
    </div>
  );
}
