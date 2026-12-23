import { ArrowRight } from "lucide-react";
import { Button } from "@/components/ui/button";
import { navigate, type Route } from "@/stores/router";

/** Leads from a panel to the page that shows everything about it. */
export const More = ({ label, to }: { label: string; to: Route }) => (
  <Button variant="ghost" size="sm" className="-mr-2.5" onClick={() => navigate(to)}>
    {label}
    <ArrowRight aria-hidden />
  </Button>
);
