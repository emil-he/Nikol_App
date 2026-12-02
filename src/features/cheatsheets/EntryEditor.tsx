import * as React from "react";
import { EditorContent, useEditor, useEditorState, type Editor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import Mathematics from "@tiptap/extension-mathematics";
import { Bold, Code, Heading3, Italic, Link2, List, ListOrdered, Quote, Sigma, Undo2, Redo2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/field";
import { Tooltip } from "@/components/ui/overlay";
import { cn } from "@/lib/cn";
import { shortcutLabel } from "@/lib/platform";
import { sanitizeRichHtml } from "./richHtml";

type Pending = { kind: "link"; value: string } | { kind: "math"; value: string; pos: number | null } | null;

function ToolButton({ label, shortcut, active, onClick, children }: { label: string; shortcut?: string; active?: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
    <Tooltip content={shortcut ? `${label} (${shortcutLabel(shortcut)})` : label}>
      <button
        type="button"
        aria-label={label}
        aria-pressed={active ?? undefined}
        onMouseDown={(e) => e.preventDefault()}
        onClick={onClick}
        className={cn(
          "flex size-7 items-center justify-center rounded-sm text-fg-secondary hover:bg-hover hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus [&_svg]:size-4",
          active && "bg-selected text-fg",
        )}
      >
        {children}
      </button>
    </Tooltip>
  );
}

function Toolbar({ editor, onLink, onMath }: { editor: Editor; onLink: () => void; onMath: () => void }) {
  const s = useEditorState({
    editor,
    selector: ({ editor: e }) => ({
      bold: e.isActive("bold"),
      italic: e.isActive("italic"),
      h3: e.isActive("heading", { level: 3 }),
      bullet: e.isActive("bulletList"),
      ordered: e.isActive("orderedList"),
      code: e.isActive("code"),
      quote: e.isActive("blockquote"),
      link: e.isActive("link"),
      canUndo: e.can().undo(),
      canRedo: e.can().redo(),
    }),
  });
  return (
    <div role="toolbar" aria-label="Formatting" className="chrome flex flex-wrap items-center gap-0.5 border-b border-line-subtle px-1.5 py-1">
      <ToolButton label="Bold" shortcut="mod+b" active={s.bold} onClick={() => editor.chain().focus().toggleBold().run()}>
        <Bold />
      </ToolButton>
      <ToolButton label="Italic" shortcut="mod+i" active={s.italic} onClick={() => editor.chain().focus().toggleItalic().run()}>
        <Italic />
      </ToolButton>
      <ToolButton label="Heading" active={s.h3} onClick={() => editor.chain().focus().toggleHeading({ level: 3 }).run()}>
        <Heading3 />
      </ToolButton>
      <span className="mx-1 h-4 w-px bg-line" aria-hidden />
      <ToolButton label="Bulleted list" shortcut="mod+shift+8" active={s.bullet} onClick={() => editor.chain().focus().toggleBulletList().run()}>
        <List />
      </ToolButton>
      <ToolButton label="Numbered list" shortcut="mod+shift+7" active={s.ordered} onClick={() => editor.chain().focus().toggleOrderedList().run()}>
        <ListOrdered />
      </ToolButton>
      <ToolButton label="Quote" shortcut="mod+shift+b" active={s.quote} onClick={() => editor.chain().focus().toggleBlockquote().run()}>
        <Quote />
      </ToolButton>
      <ToolButton label="Code" shortcut="mod+e" active={s.code} onClick={() => editor.chain().focus().toggleCode().run()}>
        <Code />
      </ToolButton>
      <span className="mx-1 h-4 w-px bg-line" aria-hidden />
      <ToolButton label="Link" shortcut="mod+k" active={s.link} onClick={onLink}>
        <Link2 />
      </ToolButton>
      <ToolButton label="Insert formula (LaTeX)" onClick={onMath}>
        <Sigma />
      </ToolButton>
      <span className="ml-auto flex">
        <ToolButton label="Undo" shortcut="mod+z" onClick={() => s.canUndo && editor.chain().focus().undo().run()}>
          <Undo2 />
        </ToolButton>
        <ToolButton label="Redo" shortcut="mod+shift+z" onClick={() => s.canRedo && editor.chain().focus().redo().run()}>
          <Redo2 />
        </ToolButton>
      </span>
    </div>
  );
}

/**
 * Rich-text editor for cheat-sheet entries: TipTap StarterKit (includes Link)
 * + Mathematics (KaTeX). Output HTML is sanitized before it leaves the editor;
 * the backend sanitizes again on write.
 */
export function EntryEditor({
  value,
  onChange,
  onReady,
  ariaLabel,
  autoFocus,
  className,
}: {
  value: string;
  onChange: (html: string) => void;
  /** Called once with the normalized initial HTML. */
  onReady?: (html: string) => void;
  ariaLabel: string;
  autoFocus?: boolean;
  className?: string;
}) {
  const [pending, setPending] = React.useState<Pending>(null);
  const pendingRef = React.useRef<HTMLInputElement>(null);
  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        heading: { levels: [2, 3] },
        link: { openOnClick: false, autolink: true, protocols: ["https", "mailto"], defaultProtocol: "https" },
      }),
      Mathematics.configure({
        katexOptions: { throwOnError: false, strict: "ignore", trust: false },
        inlineOptions: { onClick: (node, pos) => setPending({ kind: "math", value: String(node.attrs.latex ?? ""), pos }) },
      }),
    ],
    content: value,
    autofocus: autoFocus ? "end" : false,
    editorProps: {
      attributes: {
        "aria-label": ariaLabel,
        "aria-multiline": "true",
        role: "textbox",
        class: "prose-reading min-h-36 max-w-none px-4 py-3 outline-none",
      },
    },
    // The baseline is the editor's own normalization of `value`, so callers can tell
    // real edits from schema normalization (which may emit an update on load).
    onCreate: ({ editor: e }) => onReady?.(sanitizeRichHtml(e.getHTML())),
    onUpdate: ({ editor: e }) => onChange(sanitizeRichHtml(e.getHTML())),
  });

  React.useEffect(() => {
    if (pending) pendingRef.current?.focus();
  }, [pending]);

  if (!editor) return null;

  const applyPending = () => {
    if (!pending) return;
    const v = pending.value.trim();
    if (pending.kind === "link") {
      if (!v) editor.chain().focus().extendMarkRange("link").unsetLink().run();
      else if (/^(https?:\/\/|mailto:)/i.test(v)) editor.chain().focus().extendMarkRange("link").setLink({ href: v }).run();
      else editor.chain().focus().extendMarkRange("link").setLink({ href: `https://${v}` }).run();
    } else if (v) {
      if (pending.pos !== null) editor.chain().focus().updateInlineMath({ latex: v, pos: pending.pos }).run();
      else editor.chain().focus().insertInlineMath({ latex: v }).run();
    } else if (pending.pos !== null) {
      editor.chain().focus().deleteInlineMath({ pos: pending.pos }).run();
    }
    setPending(null);
  };

  return (
    <div
      className={cn("overflow-hidden rounded-md border border-line-strong bg-surface focus-within:border-accent", className)}
      onKeyDown={(e) => {
        // Undo/redo stay with the editor's own history (never a global undo, e.g. the planner's).
        if ((e.metaKey || e.ctrlKey) && (e.key.toLowerCase() === "z" || e.key.toLowerCase() === "y")) e.stopPropagation();
        if ((e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === "k") {
          e.preventDefault();
          e.stopPropagation();
          setPending({ kind: "link", value: String(editor.getAttributes("link").href ?? "") });
        }
      }}
    >
      <Toolbar
        editor={editor}
        onLink={() => setPending({ kind: "link", value: String(editor.getAttributes("link").href ?? "") })}
        onMath={() => setPending({ kind: "math", value: "", pos: null })}
      />
      {pending && (
        // Not a <form>: this sits inside the entry form, and nested forms have undefined submit behaviour.
        <div role="group" aria-label={pending.kind === "link" ? "Edit link" : "Edit formula"} className="flex items-center gap-2 border-b border-line-subtle bg-inset px-3 py-2">
          <label className="shrink-0 text-caption text-fg-secondary" htmlFor="entry-pending">
            {pending.kind === "link" ? "Link address" : "Formula (LaTeX)"}
          </label>
          <Input
            id="entry-pending"
            ref={pendingRef}
            inputSize="sm"
            value={pending.value}
            placeholder={pending.kind === "link" ? "https://…" : "e.g. \\text{WACC} = \\frac{E}{V} r_E + \\frac{D}{V} r_D (1 - T)"}
            className={pending.kind === "math" ? "font-mono" : undefined}
            onChange={(e) => setPending({ ...pending, value: e.target.value })}
            spellCheck={false}
            autoCorrect="off"
            autoCapitalize="off"
            data-gramm="false"
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                e.stopPropagation();
                applyPending();
              }
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                setPending(null);
                editor.commands.focus();
              }
            }}
          />
          <Button size="sm" variant="secondary" onClick={applyPending}>
            {pending.kind === "link" ? (pending.value ? "Apply" : "Remove link") : pending.pos !== null ? (pending.value ? "Update" : "Remove") : "Insert"}
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setPending(null)}>
            Cancel
          </Button>
        </div>
      )}
      <EditorContent editor={editor} />
    </div>
  );
}
