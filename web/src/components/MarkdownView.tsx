import React from "react";

interface Props {
  content: string;
}

function renderInline(line: string): React.ReactNode[] {
  const parts = line.split(/(`[^`]+`|\*\*[^*]+\*\*)/g);
  return parts.map((part, i) => {
    if (part.startsWith("`") && part.endsWith("`")) {
      return (
        <code
          key={i}
          className="rounded bg-zinc-800 px-1.5 py-0.5 font-mono text-[0.85em] text-orange-300"
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    if (part.startsWith("**") && part.endsWith("**")) {
      return (
        <strong key={i} className="font-semibold text-zinc-50">
          {part.slice(2, -2)}
        </strong>
      );
    }
    return <React.Fragment key={i}>{part}</React.Fragment>;
  });
}

export function MarkdownView({ content }: Props) {
  const blocks = content.split(/\n\n+/);
  return (
    <div className="space-y-3 text-sm leading-relaxed text-zinc-300">
      {blocks.map((block, idx) => {
        const lines = block.split("\n");
        const isList = lines.every(
          (l) => l.trim().startsWith("* ") || l.trim().startsWith("- ")
        );
        if (isList) {
          return (
            <ul key={idx} className="list-disc space-y-1.5 pl-5">
              {lines.map((l, li) => (
                <li key={li}>{renderInline(l.trim().slice(2))}</li>
              ))}
            </ul>
          );
        }
        return <p key={idx}>{renderInline(block)}</p>;
      })}
    </div>
  );
}
