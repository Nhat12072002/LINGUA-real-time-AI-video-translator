import { type ClassValue, clsx } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

// The names that differ from the defaults of Tailwind. Without them `text-md` counts as a colour.
const merge = extendTailwindMerge({
  extend: { theme: { text: ["2xs", "md"], shadow: ["raised", "panel", "popup"] } },
});

/** Joins class names. A later class wins over an earlier one for the same property. */
export const cn = (...classes: ClassValue[]) => merge(clsx(classes));
