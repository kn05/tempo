import { Check, FolderKanban, Inbox, Search, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useFloatingPopover } from "../lib/useFloatingPopover";
import type { TickTickProject } from "../types";

interface ProjectPickerProps {
  projects: TickTickProject[];
  selectedProjectId: string | null;
  onChange: (projectId: string | null) => void;
  compact?: boolean;
  align?: "left" | "right";
  placeholder?: string;
}

export function ProjectPicker({
  projects,
  selectedProjectId,
  onChange,
  compact = false,
  align = "right",
  placeholder = "프로젝트",
}: ProjectPickerProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const containerRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);

  const popoverLayout = useFloatingPopover({
    open,
    triggerRef,
    popoverRef,
    preferredWidth: 256,
    preferredMaxHeight: 320,
    align,
  });

  const selected = useMemo(
    () => projects.find((p) => p.id === selectedProjectId) ?? null,
    [projects, selectedProjectId],
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return projects;
    return projects.filter((p) => p.name.toLowerCase().includes(q));
  }, [projects, query]);

  useEffect(() => {
    if (!open) return;
    const rafId = window.requestAnimationFrame(() => {
      searchInputRef.current?.focus();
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

  function selectProject(id: string | null) {
    onChange(id);
    setOpen(false);
    setQuery("");
  }

  return (
    <div ref={containerRef} className="relative">
      <button
        ref={triggerRef}
        type="button"
        onClick={() => setOpen((v) => !v)}
        title={selected ? selected.name : placeholder}
        className={`inline-flex items-center gap-1.5 rounded-lg transition-colors ${
          compact ? "h-8 px-2.5 text-xs" : "h-8 px-2.5 text-xs"
        } ${
          selected
            ? "bg-control text-fg ring-1 ring-inset ring-line hover:bg-control-hover"
            : "text-fg-muted hover:bg-control hover:text-fg"
        }`}
      >
        {selected ? (
          <>
            <span
              className="h-2 w-2 shrink-0 rounded-full"
              style={{ backgroundColor: selected.color ?? "#6366f1" }}
            />
            <span className="max-w-[110px] truncate font-medium">{selected.name}</span>
          </>
        ) : (
          <>
            <FolderKanban className="h-3.5 w-3.5 shrink-0" />
            {!compact && <span className="hidden sm:inline">{placeholder}</span>}
          </>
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
            className="shadow-popover fixed z-[70] flex w-64 max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-xl border border-line bg-elevated/98 backdrop-blur-xl"
          >
            <div className="flex shrink-0 items-center gap-2 border-b border-line-subtle px-3 py-2">
              <Search className="h-3.5 w-3.5 shrink-0 text-fg-faint" />
              <input
                ref={searchInputRef}
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    if (filtered.length === 1) {
                      selectProject(filtered[0].id);
                    }
                  }
                }}
                placeholder="프로젝트 검색..."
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
              <button
                type="button"
                onClick={() => selectProject(null)}
                className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors ${
                  selectedProjectId === null
                    ? "bg-indigo-500/15 text-indigo-700 dark:text-indigo-300"
                    : "text-fg-muted hover:bg-control hover:text-fg"
                }`}
              >
                <span>없음</span>
                {selectedProjectId === null && <Check className="h-3.5 w-3.5 shrink-0" />}
              </button>

              {filtered.length === 0 ? (
                <div className="px-2.5 py-4 text-center text-xs text-fg-muted">결과 없음</div>
              ) : (
                filtered.map((project) => {
                  const active = project.id === selectedProjectId;
                  return (
                    <button
                      key={project.id}
                      type="button"
                      onClick={() => selectProject(project.id)}
                      className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors ${
                        active
                          ? "bg-indigo-500/15 text-indigo-700 dark:text-indigo-200"
                          : "text-fg-secondary hover:bg-control hover:text-fg"
                      }`}
                    >
                      <span className="flex min-w-0 items-center gap-2">
                        {project.isInbox ? (
                          <Inbox className="h-3.5 w-3.5 shrink-0 text-fg-muted" />
                        ) : (
                          <span
                            className="h-2 w-2 shrink-0 rounded-full"
                            style={{ backgroundColor: project.color ?? "#6366f1" }}
                          />
                        )}
                        <span className="truncate">{project.name}</span>
                      </span>
                      {active && (
                        <Check className="h-3.5 w-3.5 shrink-0 text-indigo-600 dark:text-indigo-400" />
                      )}
                    </button>
                  );
                })
              )}
            </div>
          </div>,
          document.body,
        )}
    </div>
  );
}
