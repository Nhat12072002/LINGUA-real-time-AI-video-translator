import {
  BD, BG, BR, CN, CZ, DE, DK, EE, ES, FI, FR, GR, HK, HR, HU, ID, IL, IN, IR, IT, JP, KH, KR, LA, LT, LV, MM, MY, NL,
  NO, PH, PK, PL, RO, RS, RU, SA, SE, SI, SK, TH, TR, TW, UA, US, VN,
} from "country-flag-icons/react/3x2";
import { Languages } from "lucide-react";
import { cn } from "@/lib/cn";

/** Only the countries of `Language.flag`, so that the other 200 stay out of the program. */
const FLAGS = new Map(
  Object.entries({
    BD, BG, BR, CN, CZ, DE, DK, EE, ES, FI, FR, GR, HK, HR, HU, ID, IL, IN, IR, IT, JP, KH, KR, LA, LT, LV, MM, MY, NL,
    NO, PH, PK, PL, RO, RS, RU, SA, SE, SI, SK, TH, TR, TW, UA, US, VN,
  }),
);

/** The flag of `Language.flag`. A language without a country gets a neutral mark. Decoration only, so name the language too. */
export function Flag({ country, className }: { country: string | null | undefined; className?: string }) {
  const Icon = country ? FLAGS.get(country) : undefined;
  const box = cn("h-3.5 w-5.25 shrink-0 overflow-hidden rounded-[3px]", className);
  if (Icon) {
    // The ring keeps white flags visible on a white surface.
    return (
      <span aria-hidden className={cn(box, "relative inline-flex after:absolute after:inset-0 after:rounded-[3px] after:border after:border-ink/15")}>
        <Icon className="size-full!" />
      </span>
    );
  }
  return (
    <span aria-hidden className={cn(box, "inline-flex items-center justify-center bg-hover text-ink-2")}>
      <Languages className="size-3!" />
    </span>
  );
}
