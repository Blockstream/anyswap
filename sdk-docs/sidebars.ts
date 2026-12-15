import type { SidebarsConfig } from "@docusaurus/plugin-content-docs";

const sidebars: SidebarsConfig = {
  guide: [
    "overview",
    "quickstart",
    "swaps",
    "driving",
    "refunds",
    "recovery",
    "liquid",
    "errors",
    "configuration",
    "enterprise",
    "bring-your-own",
    "platforms",
    "boltz",
    {
      type: "category",
      label: "API reference",
      items: [
        { type: "link", label: "Rust", href: "https://docs.rs/anyswap-sdk" },
        {
          type: "doc",
          label: "TypeScript",
          id: "typescript/reference/Reference",
        },
      ],
    },
  ],
};

export default sidebars;
