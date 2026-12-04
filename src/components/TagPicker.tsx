import { Check, Plus, Search, Tag as TagIcon, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useFloatingPopover } from "../lib/useFloatingPopover";
import type { Tag } from "../types";

const TAG_COLOR_SWATCHES = [
  "#6366f1",
  "#0ea5e9",
  "#10b981",
  "#f59e0b",
  "#f43f5e",
  "#8b5cf6",
  "#ec4899",
];

function pickColorForTagName(name: string): string {
  let hash = 0;
  for (let i = 0; i < name.length; i += 1) {
    hash = (hash * 31 + name.charCodeAt(i)) | 0;
  }
  return TAG_COLOR_SWATCHES[Math.abs(hash) % TAG_COLOR_SWATCHES.length];
}

interface TagPickerProps {
  tags: Tag[];
  selectedTagIds: string[];
  onChange: (nextTagIds: string[]) => void;
  onCreateTag: (name: string, color?: string | null) => Promise<Tag>;
  onDeleteTag?: (id: string) => Promise<void>;
  compact?: boolean;
  align?: "left" | "right";
}

export function TagPicker({
  tags,
  selectedTagIds,
  onChange,
  onCreateTag,
  onDeleteTag,
  compact = false,
  align = "right",
}: TagPickerProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [creating, setCreating] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const popoverLayout = useFloatingPopover({
    open,
    triggerRef,
    popoverRef,
    preferredWidth: 272,
    preferredMaxHeight: 340,
    align,
  });

  const selectedSet = useMemo(() => new Set(selectedTagIds), [selectedTagIds]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return tags;
    return tags.filter((t) => t.name.toLowerCase().includes(q));
  }, [tags, query]);

  const trimmedQuery = query.trim();
  const canCreateNew =
    trimmedQuery.length > 0 &&
    !tags.some((t) => t.name.toLowerCase() === trimmedQuery.toLowerCase());

  useEffect(() => {
    if (!open) return;
    const rafId = window.requestAnimationFrame(() => {
      inputRef.current?.focus();
    });

    function handleClickOutside(event: MouseEvent) {
      const target = event.target as Node;
      if (
        containerRef.current?.contains(target) ||
        popoverRef.current?.contains(target)
      ) {
        return;
      }
      setOpen(false);
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.stopPropagation();
        setOpen(false);
      }
    }

    document.addEventListener("mousedown", handleClickOutside);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      window.cancelAnimationFrame(rafId);
      document.removeEventListener("mousedown", handleClickOutside);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [open]);

  function toggleTag(id: string) {
    if (selectedSet.has(id)) {
      onChange(selectedTagIds.filter((tid) => tid !== id));
    } else {
      onChange([...selectedTagIds, id]);
    }
  }

  async function handleCreate() {
    if (!canCreateNew || creating) return;
    setCreating(true);
    try {
      const created = await onCreateTag(trimmedQuery, pickColorForTagName(trimmedQuery));
      if (!selectedSet.has(created.id)) {
        onChange([...selectedTagIds, created.id]);
      }
      setQuery("");
    } finally {
      setCreating(false);
    }
  }

  return (
    <div ref={containerRef} className="relative">
      <button
        ref={triggerRef}
        type="button"
        onClick={() => setOpen((v) => !v)}
        title={selectedTagIds.length > 0 ? `태그 ${selectedTagIds.length}` : "태그"}
        className={`inline-flex items-center gap-1.5 rounded-lg transition-colors ${
          compact ? "h-8 px-2 text-xs" : "h-8 px-2 text-xs"
        } ${
          selectedTagIds.length > 0
            ? "bg-indigo-500/15 text-indigo-700 ring-1 ring-inset ring-indigo-500/30 hover:bg-indigo-500/20 dark:text-indigo-200"
            : "text-fg-muted hover:bg-control hover:text-fg"
        }`}
      >
        <TagIcon className="h-3.5 w-3.5 shrink-0" />
        {selectedTagIds.length > 0 && (
          <span className="font-mono text-[11px] font-semibold tabular-nums">
            {selectedTagIds.length}
          </span>
        )}
      </button>

      {open &&
        popoverLayout &&
        createPortal(
          <div
            ref={popoverRef}
            style={{
              top: popoverLayout.top,
              bottom: popoverLayout.bottom,
              left: popoverLayout.left,
              maxHeight: popoverLayout.maxHeight,
            }}
            className="shadow-popover fixed z-[70] flex w-[272px] max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-xl border border-line bg-elevated/98 backdrop-blur-xl"
          >
            <div className="flex shrink-0 items-center gap-2 border-b border-line-subtle px-3 py-2">
              <Search className="h-3.5 w-3.5 shrink-0 text-fg-faint" />
              <input
                ref={inputRef}
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    if (canCreateNew) {
                      void handleCreate();
                    } else if (filtered.length === 1) {
                      toggleTag(filtered[0].id);
                    }
                  }
                }}
                placeholder="태그 검색 · 추가..."
                className="min-w-0 flex-1 bg-transparent text-xs text-fg placeholder:text-fg-faint focus:outline-none"
              />
              {query && (
                <button
                  type="button"
                  onClick={() => setQuery("")}
                  className="shrink-0 text-fg-faint hover:text-fg-secondary"
                >
                  <X className="h-3 w-3" />
                </button>
              )}
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto p-1">
              {canCreateNew && (
                <button
                  type="button"
                  disabled={creating}
                  onClick={() => void handleCreate()}
                  className="mb-1 flex w-full items-center justify-between gap-2 rounded-lg bg-indigo-500/15 px-2.5 py-1.5 text-left text-xs font-medium text-indigo-700 transition-colors hover:bg-indigo-500/25 disabled:opacity-50 dark:text-indigo-300"
                >
                  <span className="flex min-w-0 items-center gap-1.5">
                    <Plus className="h-3.5 w-3.5 shrink-0" />
                    <span className="truncate">#{trimmedQuery}</span>
                  </span>
                  <span className="shrink-0 text-[10px] text-indigo-600/70 dark:text-indigo-300/70">
                    Enter
                  </span>
                </button>
              )}

              {filtered.length === 0 && !canCreateNew ? (
                <div className="px-2.5 py-4 text-center text-xs text-fg-muted">태그 없음</div>
              ) : (
                filtered.map((tag) => {
                  const checked = selectedSet.has(tag.id);
                  return (
                    <div
                      key={tag.id}
                      className={`group flex items-center justify-between rounded-lg px-2 py-1.5 text-xs transition-colors ${
                        checked
                          ? "bg-indigo-500/15 text-indigo-700 dark:text-indigo-200"
                          : "text-fg-secondary hover:bg-control hover:text-fg"
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() => toggleTag(tag.id)}
                        className="flex min-w-0 flex-1 items-center gap-2 text-left"
                      >
                        <span
                          className={`flex h-3.5 w-3.5 shrink-0 items-center justify-center rounded border ${
                            checked
                              ? "border-indigo-500 bg-indigo-500 text-white dark:border-indigo-400"
                              : "border-line-strong bg-input"
                          }`}
                        >
                          {checked && <Check className="h-2.5 w-2.5" />}
                        </span>
                        <span
                          className="h-1.5 w-1.5 shrink-0 rounded-full"
                          style={{ backgroundColor: tag.color ?? "#6366f1" }}
                        />
                        <span className="truncate">#{tag.name}</span>
                        {tag.source === "ticktick" && (
                          <span className="shrink-0 text-[9px] font-medium text-fg-faint">TT</span>
                        )}
                      </button>

                      {onDeleteTag && tag.source !== "ticktick" && (
                        <button
                          type="button"
                          title="삭제"
                          onClick={() => {
                            if (checked) {
                              onChange(selectedTagIds.filter((tid) => tid !== tag.id));
                            }
                            void onDeleteTag(tag.id);
                          }}
                          className="ml-1 shrink-0 rounded p-1 text-fg-muted opacity-0 transition-opacity hover:bg-rose-500/15 hover:text-rose-600 group-hover:opacity-100 dark:hover:text-rose-400"
                        >
                          <Trash2 className="h-3 w-3" />
                        </button>
                      )}
                    </div>
                  );
                })
              )}
            </div>

            {selectedTagIds.length > 0 && (
              <div className="shrink-0 border-t border-line-subtle px-2.5 py-1.5 text-right">
                <button
                  type="button"
                  onClick={() => onChange([])}
                  className="text-[11px] text-fg-muted transition-colors hover:text-fg"
                >
                  초기화
                </button>
              </div>
            )}
          </div>,
          document.body,
        )}
    </div>
  );
}
