import { useEffect, useMemo, useState } from "react";
import {
  Code2,
  Eye,
  FilePlus2,
  FileText,
  Pin,
  Save,
  Search,
  SplitSquareHorizontal,
  Terminal,
  Trash2,
} from "lucide-react";
import { TargetSelector } from "../components/TargetSelector";
import { formatRelativeTime, renderMarkdown } from "../lib/markdown";
import { DOWNLOAD_TARGET_META } from "../lib/types";
import { useAppStore } from "../store/useAppStore";

type NoteScope = "all" | "scratchpad" | "addon";
type EditorMode = "split" | "edit" | "preview";

export function NotesView() {
  const activeTarget = useAppStore((s) => s.activeTarget);
  const notes = useAppStore((s) => s.notes);
  const selectedNoteId = useAppStore((s) => s.selectedNoteId);
  const addons = useAppStore((s) => s.addons);
  const setSelectedNoteId = useAppStore((s) => s.setSelectedNoteId);
  const saveNote = useAppStore((s) => s.saveNote);
  const deleteNote = useAppStore((s) => s.deleteNote);

  const [scope, setScope] = useState<NoteScope>("all");
  const [search, setSearch] = useState("");
  const [mode, setMode] = useState<EditorMode>("split");

  const [draftId, setDraftId] = useState<string | null>(null);
  const [title, setTitle] = useState("");
  const [content, setContent] = useState("");
  const [tagsRaw, setTagsRaw] = useState("");
  const [pinned, setPinned] = useState(false);
  const [addonId, setAddonId] = useState<string | null>(null);
  const [addonName, setAddonName] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);

  const targetMeta = DOWNLOAD_TARGET_META[activeTarget];

  const activeNote = useMemo(
    () => notes.find((n) => n.id === selectedNoteId) ?? null,
    [notes, selectedNoteId]
  );

  useEffect(() => {
    if (activeNote) {
      setDraftId(activeNote.id);
      setTitle(activeNote.title);
      setContent(activeNote.content);
      setTagsRaw(activeNote.tags.join(", "));
      setPinned(activeNote.pinned);
      setAddonId(activeNote.addonId);
      setAddonName(activeNote.addonName);
      setDirty(false);
    }
  }, [activeNote?.id]);

  const filteredNotes = useMemo(() => {
    const q = search.trim().toLowerCase();
    return notes.filter((n) => {
      if (scope === "scratchpad" && n.addonId !== null) return false;
      if (scope === "addon" && n.addonId === null) return false;
      if (!q) return true;
      return (
        n.title.toLowerCase().includes(q) ||
        n.content.toLowerCase().includes(q) ||
        n.tags.some((t) => t.toLowerCase().includes(q)) ||
        (n.addonName ?? "").toLowerCase().includes(q)
      );
    });
  }, [notes, scope, search]);

  function startNewNote() {
    setSelectedNoteId(null);
    setDraftId(null);
    setTitle("New Note");
    setContent("");
    setTagsRaw("");
    setPinned(false);
    setAddonId(null);
    setAddonName(null);
    setDirty(true);
  }

  async function handleSave() {
    const tags = tagsRaw
      .split(",")
      .map((t) => t.trim())
      .filter(Boolean);
    const saved = await saveNote({
      id: draftId,
      title: title.trim() || "Untitled Note",
      content,
      tags,
      addonId,
      addonName,
      pinned,
    });
    if (saved) {
      setDraftId(saved.id);
      setDirty(false);
    }
  }

  function insertSnippet(snippet: string) {
    setContent((prev) => (prev ? `${prev}\n\n${snippet}` : snippet));
    setDirty(true);
  }

  const showEditor = draftId !== null || dirty;

  return (
    <>
      <header className="view-header">
        <div className="view-heading">
          <h1>Notes &amp; Scratchpad</h1>
          <div className="view-subtitle">
            Local Markdown workspace for macros, Lua snippets, addon ideas, and per-addon notes
          </div>
        </div>
        <div className="header-actions">
          <TargetSelector id="notes-target-select" label="WoW Version" />
          <button
            id="btn-new-note"
            type="button"
            className="btn btn-primary"
            onClick={startNewNote}
          >
            <FilePlus2 size={14} />
            New Note
          </button>
        </div>
      </header>

      <div className="notes-layout">
        <aside className="notes-list-pane" aria-label="Notes list">
          <div className="notes-list-controls">
            <div className="search-box" style={{ minWidth: 0, maxWidth: "none" }}>
              <Search size={14} />
              <input
                className="input"
                placeholder="Search notes or #tags..."
                value={search}
                onChange={(e) => setSearch(e.target.value)}
              />
            </div>
            <div className="chip-group">
              {(
                [
                  ["all", "All"],
                  ["scratchpad", "Scratchpad"],
                  ["addon", "Addon Notes"],
                ] as Array<[NoteScope, string]>
              ).map(([k, label]) => (
                <button
                  key={k}
                  type="button"
                  className={`chip ${scope === k ? "active" : ""}`}
                  onClick={() => setScope(k)}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          <div className="notes-list-scroll">
            {filteredNotes.length === 0 ? (
              <div style={{ padding: 18, fontSize: 12.5, color: "var(--text-muted)" }}>
                No notes yet. Click <strong>New Note</strong> to start your scratchpad.
              </div>
            ) : (
              filteredNotes.map((n) => (
                <button
                  key={n.id}
                  type="button"
                  className={`note-list-item ${selectedNoteId === n.id ? "active" : ""}`}
                  onClick={() => setSelectedNoteId(n.id)}
                >
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 6,
                    }}
                  >
                    <span
                      style={{
                        fontWeight: 600,
                        fontSize: 13,
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {n.title}
                    </span>
                    {n.pinned && <Pin size={12} style={{ color: "var(--accent)", flexShrink: 0 }} />}
                  </div>
                  <div className="addon-meta-line">
                    {n.addonName && <span className="source-tag">{n.addonName}</span>}
                    <span>{formatRelativeTime(n.updatedAt)}</span>
                  </div>
                </button>
              ))
            )}
          </div>
        </aside>

        <section className="note-editor-pane">
          {!showEditor ? (
            <div className="empty-state" style={{ flex: 1 }}>
              <div className="empty-state-icon">
                <FileText size={24} />
              </div>
              <h2>Your local WoW &amp; addon dev scratchpad</h2>
              <p>
                Keep raid macros, WeakAura reminders, Lua snippets, or per-addon configuration
                notes right beside your addons—stored locally in SQLite.
              </p>
              <button type="button" className="btn btn-primary" onClick={startNewNote}>
                <FilePlus2 size={14} />
                Create First Note
              </button>
            </div>
          ) : (
            <>
              <div className="note-editor-toolbar">
                <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                  <button
                    type="button"
                    className={`btn btn-sm ${mode === "edit" ? "btn-primary" : ""}`}
                    onClick={() => setMode("edit")}
                  >
                    Edit
                  </button>
                  <button
                    type="button"
                    className={`btn btn-sm ${mode === "split" ? "btn-primary" : ""}`}
                    onClick={() => setMode("split")}
                  >
                    <SplitSquareHorizontal size={13} />
                    Split
                  </button>
                  <button
                    type="button"
                    className={`btn btn-sm ${mode === "preview" ? "btn-primary" : ""}`}
                    onClick={() => setMode("preview")}
                  >
                    <Eye size={13} />
                    Preview
                  </button>

                  <span style={{ width: 1, height: 18, background: "var(--border-subtle)", margin: "0 4px" }} />

                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    title="Insert Lua code block"
                    onClick={() =>
                      insertSnippet(
                        "```lua\nlocal f = CreateFrame(\"Frame\")\nf:RegisterEvent(\"PLAYER_LOGIN\")\nf:SetScript(\"OnEvent\", function() print(\"Loaded\") end)\n```"
                      )
                    }
                  >
                    <Code2 size={13} />
                    + Lua
                  </button>
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    title="Insert WoW macro template"
                    onClick={() =>
                      insertSnippet("```text\n#showtooltip\n/cast [@mouseover,help,nodead][] Spell Name\n```")
                    }
                  >
                    <Terminal size={13} />
                    + Macro
                  </button>
                </div>

                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <button
                    type="button"
                    className={`btn btn-sm ${pinned ? "btn-primary" : ""}`}
                    onClick={() => {
                      setPinned((p) => !p);
                      setDirty(true);
                    }}
                    title="Pin note to top"
                  >
                    <Pin size={13} />
                    {pinned ? "Pinned" : "Pin"}
                  </button>

                  {draftId && (
                    <button
                      type="button"
                      className="btn btn-danger btn-sm"
                      onClick={() => deleteNote(draftId)}
                    >
                      <Trash2 size={13} />
                    </button>
                  )}

                  <button
                    id="btn-save-note"
                    type="button"
                    className="btn btn-primary btn-sm"
                    onClick={handleSave}
                  >
                    <Save size={13} />
                    {dirty ? "Save*" : "Saved"}
                  </button>
                </div>
              </div>

              <input
                id="note-title-input"
                className="note-title-input"
                placeholder="Note title..."
                value={title}
                onChange={(e) => {
                  setTitle(e.target.value);
                  setDirty(true);
                }}
              />

              <div
                style={{
                  display: "flex",
                  gap: 10,
                  padding: "0 18px 10px",
                  borderBottom: "1px solid var(--border-subtle)",
                  flexWrap: "wrap",
                }}
              >
                <input
                  className="input"
                  style={{ flex: 1, minWidth: 160, padding: "5px 9px", fontSize: 12 }}
                  placeholder="Tags (comma-separated: macros, lua, raid)"
                  value={tagsRaw}
                  onChange={(e) => {
                    setTagsRaw(e.target.value);
                    setDirty(true);
                  }}
                />
                <select
                  className="select"
                  style={{ padding: "5px 9px", fontSize: 12 }}
                  aria-label="Link note to an addon"
                  value={addonId ?? ""}
                  onChange={(e) => {
                    const nextId = e.target.value || null;
                    const found = addons.find((a) => a.id === nextId);
                    setAddonId(nextId);
                    setAddonName(found?.name ?? null);
                    setDirty(true);
                  }}
                >
                  <option value="">Global Scratchpad (unlinked)</option>
                  {addons.map((a) => (
                    <option key={a.id} value={a.id}>
                      Linked ({targetMeta.label}): {a.name}
                    </option>
                  ))}
                </select>
              </div>

              <div className={`note-split ${mode !== "split" ? "single" : ""}`}>
                {(mode === "edit" || mode === "split") && (
                  <textarea
                    id="note-content-textarea"
                    className="note-textarea"
                    placeholder="Write Markdown here... Supports headings, checklists, tables, /macros, and ```lua blocks."
                    value={content}
                    onChange={(e) => {
                      setContent(e.target.value);
                      setDirty(true);
                    }}
                  />
                )}
                {(mode === "preview" || mode === "split") && (
                  <div
                    className="markdown-preview selectable"
                    dangerouslySetInnerHTML={{
                      __html:
                        renderMarkdown(content) ||
                        "<p style='color:var(--text-muted)'>Live Markdown preview appears here.</p>",
                    }}
                  />
                )}
              </div>
            </>
          )}
        </section>
      </div>
    </>
  );
}
