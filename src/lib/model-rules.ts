/** Some models may only be used by rules, and everybody who hands such a model on has to name them. */
import { msg } from "@/i18n";
import type { LocalModel } from "@/types";

/** The page with the rules. `null` for models without any. */
export const rulesOf = ({ license, licenseUrl }: LocalModel): string | null =>
  license.startsWith("OpenRAIL") ? licenseUrl : null;

export const RULES_IN_SHORT = msg(
  "For example, do not imitate people without their consent, and say that a machine speaks when you pass the sound on.",
);
