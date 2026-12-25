import { useEffect, useState } from 'react';
import {
  Archive,
  Binary,
  Code2,
  FolderOpen,
  Info,
  Pause,
  Play,
  RotateCw,
  X,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import { getFileCategory } from '../lib/fsOps';
import type { FsNode } from '../lib/fsTypes';
import {
  computePreviewDigest,
  formatBytes,
  formatDateTime,
  formatDuration,
  formatHexDump,
  tokenizeCodeLine,
  windowTextLines,
} from '../lib/preview';

interface QuickPreviewModalProps {
  node: FsNode | null;
  onClose: () => void;
  onOpenArchive?: (node: FsNode) => void;
  onExtractArchive?: (node: FsNode) => void;
}

export function QuickPreviewModal({
  node,
  onClose,
  onOpenArchive,
  onExtractArchive,
}: QuickPreviewModalProps) {
  const [zoom, setZoom] = useState(1);
  const [rotation, setRotation] = useState(0);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [dragging, setDragging] = useState<{ x: number; y: number; origX: number; origY: number } | null>(null);
  const [viewMode, setViewMode] = useState<'formatted' | 'hex'>('formatted');
  const [showInfo, setShowInfo] = useState(false);
  const [imgFailed, setImgFailed] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [playPos, setPlayPos] = useState(0);

  useEffect(() => {
    setZoom(1);
    setRotation(0);
    setPan({ x: 0, y: 0 });
    setViewMode('formatted');
    setShowInfo(false);
    setImgFailed(false);
    setPlaying(false);
    setPlayPos(0);
  }, [node?.id]);

  useEffect(() => {
    if (!node) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [node, onClose]);

  useEffect(() => {
    if (!playing || !node?.durationSec) return;
    const timer = window.setInterval(() => {
      setPlayPos((prev) => {
        if (prev + 1 >= (node.durationSec ?? 0)) {
          setPlaying(false);
          return 0;
        }
        return prev + 1;
      });
    }, 1000);
    return () => window.clearInterval(timer);
  }, [playing, node?.durationSec]);

  if (!node) return null;

  const category = getFileCategory(node);
  const textPayload =
    node.content ??
    `File: ${node.name}\nSize: ${formatBytes(node.size)}\nModified: ${formatDateTime(node.modifiedAt)}`;
  const windowed = windowTextLines(textPayload, 200);
  const hexRows = viewMode === 'hex' ? formatHexDump(textPayload, 384) : [];
  const digest = computePreviewDigest(`${node.name}:${node.size}:${textPayload.slice(0, 128)}`);

  return (
    <div
      className="fixed inset-0 z-50 flex flex-col bg-[var(--rf-preview-canvas)] text-[var(--rf-on-preview)]"
      role="dialog"
      aria-modal="true"
      aria-label={`Preview ${node.name}`}
    >
      {/* Top toolbar */}
      <div className="h-[56px] px-4 flex items-center justify-between gap-4 border-b border-white/10 shrink-0">
        <div className="flex items-center gap-3 min-w-0">
          <button
            type="button"
            onClick={onClose}
            aria-label="Close preview"
            className="w-10 h-10 flex items-center justify-center rounded-lg hover:bg-white/10 cursor-pointer shrink-0"
          >
            <X className="w-5 h-5" />
          </button>
          <div className="min-w-0">
            <h2 className="text-[15px] font-medium truncate">{node.name}</h2>
            <p className="text-[12px] text-[var(--rf-on-preview-muted)] tabular-nums truncate">
              {formatBytes(node.size)}
              {node.dimensions ? ` · ${node.dimensions.width} × ${node.dimensions.height}` : ''}
              {' · '}
              {formatDateTime(node.modifiedAt)}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          {category === 'image' && node.imageUrl && (
            <>
              <button
                type="button"
                onClick={() => setZoom((z) => Math.max(0.5, Number((z - 0.25).toFixed(2))))}
                aria-label="Zoom out"
                className="w-10 h-10 flex items-center justify-center rounded-lg hover:bg-white/10 cursor-pointer"
              >
                <ZoomOut className="w-[18px] h-[18px]" />
              </button>
              <button
                type="button"
                onClick={() => {
                  setZoom(1);
                  setPan({ x: 0, y: 0 });
                }}
                className="px-2.5 h-9 rounded-lg hover:bg-white/10 text-[13px] font-mono tabular-nums cursor-pointer whitespace-nowrap"
              >
                {Math.round(zoom * 100)}%
              </button>
              <button
                type="button"
                onClick={() => setZoom((z) => Math.min(4, Number((z + 0.25).toFixed(2))))}
                aria-label="Zoom in"
                className="w-10 h-10 flex items-center justify-center rounded-lg hover:bg-white/10 cursor-pointer"
              >
                <ZoomIn className="w-[18px] h-[18px]" />
              </button>
              <button
                type="button"
                onClick={() => setRotation((r) => (r + 90) % 360)}
                aria-label="Rotate 90 degrees"
                className="w-10 h-10 flex items-center justify-center rounded-lg hover:bg-white/10 cursor-pointer"
              >
                <RotateCw className="w-[18px] h-[18px]" />
              </button>
            </>
          )}

          {(category === 'code' || category === 'document') && (
            <div className="flex items-center bg-white/10 rounded-lg p-0.5 mr-1">
              <button
                type="button"
                onClick={() => setViewMode('formatted')}
                className={`px-2.5 h-8 rounded-md text-[12px] font-medium flex items-center gap-1.5 cursor-pointer whitespace-nowrap ${
                  viewMode === 'formatted' ? 'bg-white text-[#12100E]' : 'text-white/80 hover:text-white'
                }`}
              >
                <Code2 className="w-3.5 h-3.5" />
                <span>Text</span>
              </button>
              <button
                type="button"
                onClick={() => setViewMode('hex')}
                className={`px-2.5 h-8 rounded-md text-[12px] font-medium flex items-center gap-1.5 cursor-pointer whitespace-nowrap ${
                  viewMode === 'hex' ? 'bg-white text-[#12100E]' : 'text-white/80 hover:text-white'
                }`}
              >
                <Binary className="w-3.5 h-3.5" />
                <span>Hex</span>
              </button>
            </div>
          )}

          <button
            type="button"
            onClick={() => setShowInfo((s) => !s)}
            aria-label="Toggle file info"
            className={`w-10 h-10 flex items-center justify-center rounded-lg cursor-pointer ${
              showInfo ? 'bg-[var(--rf-accent)] text-[#1B0C05]' : 'hover:bg-white/10'
            }`}
          >
            <Info className="w-[18px] h-[18px]" />
          </button>
        </div>
      </div>

      {/* Main preview viewport */}
      <div className="flex-1 flex min-h-0 overflow-hidden relative">
        <div className="flex-1 overflow-auto flex items-center justify-center p-4 sm:p-6">
          {category === 'image' && node.imageUrl && !imgFailed ? (
            <div
              className={`w-full h-full flex items-center justify-center overflow-hidden ${
                zoom > 1 ? 'cursor-grab active:cursor-grabbing' : ''
              }`}
              onPointerDown={(e) => {
                if (zoom <= 1) return;
                setDragging({ x: e.clientX, y: e.clientY, origX: pan.x, origY: pan.y });
              }}
              onPointerMove={(e) => {
                if (!dragging) return;
                setPan({
                  x: dragging.origX + (e.clientX - dragging.x),
                  y: dragging.origY + (e.clientY - dragging.y),
                });
              }}
              onPointerUp={() => setDragging(null)}
              onPointerCancel={() => setDragging(null)}
            >
              <img
                src={node.imageUrl}
                alt={node.name}
                referrerPolicy="no-referrer"
                onError={() => setImgFailed(true)}
                draggable={false}
                style={{
                  transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${zoom}) rotate(${rotation}deg)`,
                  transition: dragging ? 'none' : 'transform 160ms cubic-bezier(0.2, 0, 0, 1)',
                }}
                className="max-h-full max-w-full object-contain rounded-sm select-none"
              />
            </div>
          ) : category === 'archive' ? (
            <div className="w-full max-w-xl bg-[#1F1C19] border border-white/10 rounded-xl p-6 space-y-5">
              <div className="flex items-start gap-4">
                <div className="w-12 h-12 rounded-lg bg-[#3A2015] text-[#FF9A68] flex items-center justify-center shrink-0">
                  <Archive className="w-6 h-6" />
                </div>
                <div className="min-w-0">
                  <h3 className="text-[17px] font-semibold truncate">{node.name}</h3>
                  <p className="text-[13px] text-[var(--rf-on-preview-muted)] mt-1 tabular-nums">
                    {(node.archiveFormat ?? 'zip').toUpperCase()} · {node.archiveEntries?.length ?? 0} entries ·{' '}
                    {formatBytes(node.size)}
                  </p>
                </div>
              </div>

              <div className="border-t border-white/10 divide-y divide-white/10 max-h-[260px] overflow-y-auto">
                {(node.archiveEntries ?? []).slice(0, 12).map((entry) => (
                  <div key={entry.path} className="py-2.5 flex items-center justify-between gap-4 text-[13px]">
                    <span className="font-mono truncate text-white/90">{entry.path}</span>
                    <span className="text-[var(--rf-on-preview-muted)] tabular-nums shrink-0">
                      {formatBytes(entry.size)}
                    </span>
                  </div>
                ))}
              </div>

              <div className="flex flex-wrap items-center gap-3 pt-1">
                {onOpenArchive && (
                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      onOpenArchive(node);
                    }}
                    className="px-4 py-2.5 rounded-lg bg-[#E8622C] text-[#1B0C05] text-[14px] font-semibold hover:bg-[#F27A45] cursor-pointer flex items-center gap-2 whitespace-nowrap"
                  >
                    <FolderOpen className="w-4 h-4" />
                    <span>Browse as folder</span>
                  </button>
                )}
                {onExtractArchive && (
                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      onExtractArchive(node);
                    }}
                    className="px-4 py-2.5 rounded-lg border border-white/25 text-white text-[14px] font-medium hover:bg-white/10 cursor-pointer whitespace-nowrap"
                  >
                    Extract here
                  </button>
                )}
              </div>
            </div>
          ) : category === 'audio' || category === 'video' ? (
            <div className="w-full max-w-md bg-[#1F1C19] border border-white/10 rounded-xl p-6 space-y-5">
              <div>
                <p className="text-[12px] text-[var(--rf-on-preview-muted)]">
                  {category === 'audio' ? 'Audio track' : 'Video clip'} · {node.mime ?? 'Media'}
                </p>
                <h3 className="text-[18px] font-semibold mt-1 break-words">{node.name}</h3>
                {node.dimensions && (
                  <p className="text-[13px] text-[var(--rf-on-preview-muted)] mt-1 tabular-nums">
                    {node.dimensions.width} × {node.dimensions.height} · {formatBytes(node.size)}
                  </p>
                )}
              </div>

              <div className="space-y-2">
                <div className="h-1.5 w-full rounded-full bg-white/15 overflow-hidden">
                  <div
                    className="h-full bg-[#E8622C] transition-all duration-300"
                    style={{
                      width: `${node.durationSec ? (playPos / node.durationSec) * 100 : 0}%`,
                    }}
                  />
                </div>
                <div className="flex justify-between text-[12px] font-mono tabular-nums text-[var(--rf-on-preview-muted)]">
                  <span>{formatDuration(playPos)}</span>
                  <span>{formatDuration(node.durationSec ?? 0)}</span>
                </div>
              </div>

              <button
                type="button"
                onClick={() => setPlaying((p) => !p)}
                className="w-full py-2.5 rounded-lg bg-[#E8622C] text-[#1B0C05] font-semibold text-[14px] flex items-center justify-center gap-2 hover:bg-[#F27A45] cursor-pointer"
              >
                {playing ? <Pause className="w-4 h-4" /> : <Play className="w-4 h-4" />}
                <span>{playing ? 'Pause preview' : 'Play preview timer'}</span>
              </button>
              <p className="text-[12px] text-[var(--rf-on-preview-muted)]">
                On Android, media opens via FileProvider in your default system player.
              </p>
            </div>
          ) : (
            <div className="w-full max-w-4xl self-start bg-[#1A1714] border border-white/10 rounded-xl overflow-hidden">
              <div className="px-4 py-2.5 border-b border-white/10 flex items-center justify-between text-[12px] text-[var(--rf-on-preview-muted)]">
                <span className="font-mono">
                  UTF-8 · {windowed.totalLines} lines
                  {windowed.truncated ? ' (windowed to first 200 lines)' : ''}
                </span>
                <span className="font-mono tabular-nums">{formatBytes(node.size)}</span>
              </div>
              {viewMode === 'hex' ? (
                <div className="p-4 overflow-x-auto font-mono text-[13px] leading-[22px] tabular-nums">
                  {hexRows.map((row) => (
                    <div key={row.offset} className="flex gap-5 whitespace-pre">
                      <span className="text-[#A99F93]">{row.offset}</span>
                      <span className="text-[#F5F0E8]">{row.hexBytes}</span>
                      <span className="text-[#FF9A68]">{row.ascii}</span>
                    </div>
                  ))}
                </div>
              ) : (
                <div className="p-4 overflow-x-auto font-mono text-[13px] leading-[21px]">
                  {windowed.lines.map((line, i) => (
                    <div key={i} className="flex gap-4 min-w-0">
                      <span className="w-8 shrink-0 text-right select-none text-[#7C7369] tabular-nums">
                        {i + 1}
                      </span>
                      <span className="whitespace-pre text-[#F5F0E8]">
                        {line.length === 0
                          ? ' '
                          : tokenizeCodeLine(line).map((tok, ti) => {
                              const cls =
                                tok.kind === 'keyword'
                                  ? 'text-[#FF9A68]'
                                  : tok.kind === 'string'
                                  ? 'text-[#7ED8A0]'
                                  : tok.kind === 'comment'
                                  ? 'text-[#8F8579] italic'
                                  : tok.kind === 'number'
                                  ? 'text-[#F5C451]'
                                  : tok.kind === 'type'
                                  ? 'text-[#E6C7A3]'
                                  : 'text-[#F5F0E8]';
                              return (
                                <span key={ti} className={cls}>
                                  {tok.text}
                                </span>
                              );
                            })}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>

        {/* Info drawer */}
        {showInfo && (
          <aside className="w-[280px] shrink-0 bg-[#1F1C19] border-l border-white/10 p-5 overflow-y-auto space-y-5">
            <h3 className="text-[14px] font-semibold">Properties</h3>
            <dl className="space-y-3 text-[13px]">
              <div>
                <dt className="text-[var(--rf-on-preview-muted)]">Type</dt>
                <dd className="mt-0.5">{node.mime ?? category}</dd>
              </div>
              <div>
                <dt className="text-[var(--rf-on-preview-muted)]">Size</dt>
                <dd className="mt-0.5 tabular-nums font-mono">{formatBytes(node.size)} ({node.size.toLocaleString()} B)</dd>
              </div>
              <div>
                <dt className="text-[var(--rf-on-preview-muted)]">Modified</dt>
                <dd className="mt-0.5 tabular-nums">{formatDateTime(node.modifiedAt)}</dd>
              </div>
              <div>
                <dt className="text-[var(--rf-on-preview-muted)]">Storage backend</dt>
                <dd className="mt-0.5 capitalize">{node.backend}</dd>
              </div>
              <div>
                <dt className="text-[var(--rf-on-preview-muted)]">Preview digest</dt>
                <dd className="mt-0.5 font-mono text-[12px] break-all text-white/80">{digest}</dd>
              </div>
            </dl>
          </aside>
        )}
      </div>
    </div>
  );
}
