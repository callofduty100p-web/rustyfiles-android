import { useMemo } from 'react';
import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import type { FsNode } from '../lib/fsTypes';
import { formatBytes } from '../lib/preview';
import { computeStorageBreakdown, type StorageBucket } from '../lib/storageBreakdown';

interface StorageBreakdownChartProps {
  nodes: FsNode[];
}

function ChartTooltip({
  active,
  payload,
}: {
  active?: boolean;
  payload?: { payload: StorageBucket }[];
}) {
  if (!active || !payload || payload.length === 0) return null;
  const item = payload[0].payload;
  return (
    <div className="rounded-lg bg-[var(--rf-surface-raised)] border border-[var(--rf-outline)] px-3 py-2 shadow-md text-[12px] text-[var(--rf-ink)]">
      <div className="font-semibold">{item.label}</div>
      <div className="mt-0.5 text-[var(--rf-ink-muted)] tabular-nums">
        {formatBytes(item.bytes)} · {item.percent}% · {item.count}{' '}
        {item.count === 1 ? 'file' : 'files'}
      </div>
    </div>
  );
}

export function StorageBreakdownChart({ nodes }: StorageBreakdownChartProps) {
  const summary = useMemo(() => computeStorageBreakdown(nodes), [nodes]);

  if (summary.buckets.length === 0) {
    return (
      <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] p-6 text-center">
        <p className="text-[14px] font-medium text-[var(--rf-ink)]">No local files to measure</p>
        <p className="text-[13px] text-[var(--rf-ink-muted)] mt-1">
          Create or restore files to view storage distribution by type.
        </p>
      </div>
    );
  }

  const chartHeight = Math.max(196, summary.buckets.length * 36 + 24);
  const largest = summary.buckets[0];

  return (
    <div className="rounded-xl bg-[var(--rf-surface)] border border-[var(--rf-outline)] overflow-hidden">
      {/* Compact unboxed summary header */}
      <div className="px-4 py-3.5 border-b border-[var(--rf-outline)] flex flex-wrap items-baseline justify-between gap-2">
        <div>
          <div className="text-[14px] font-semibold text-[var(--rf-ink)]">
            Storage by file type
          </div>
          <div className="text-[12px] text-[var(--rf-ink-muted)] mt-0.5 tabular-nums">
            {formatBytes(summary.totalBytes)} total · {summary.totalFiles} files · Largest: {largest.label} ({formatBytes(largest.bytes)})
          </div>
        </div>
        <div className="text-[12px] font-mono tabular-nums text-[var(--rf-ink-subtle)]">
          Local {formatBytes(summary.localBytes)} · Trash {formatBytes(summary.trashBytes)}
        </div>
      </div>

      {/* Recharts horizontal bar chart */}
      <div className="px-3 pt-4 pb-2" style={{ height: chartHeight }} data-testid="storage-breakdown-chart">
        <ResponsiveContainer width="100%" height="100%">
          <BarChart
            data={summary.buckets}
            layout="vertical"
            margin={{ top: 4, right: 36, left: 8, bottom: 4 }}
            barCategoryGap="24%"
          >
            <CartesianGrid
              horizontal={false}
              stroke="var(--rf-outline)"
              strokeDasharray="3 3"
              opacity={0.7}
            />
            <XAxis
              type="number"
              tickFormatter={(value: number) => formatBytes(value)}
              tick={{ fill: 'var(--rf-ink-subtle)', fontSize: 11, fontFamily: 'JetBrains Mono, monospace' }}
              axisLine={{ stroke: 'var(--rf-outline)' }}
              tickLine={false}
            />
            <YAxis
              type="category"
              dataKey="label"
              width={86}
              tick={{ fill: 'var(--rf-ink)', fontSize: 12, fontWeight: 500 }}
              axisLine={false}
              tickLine={false}
            />
            <Tooltip
              cursor={{ fill: 'var(--rf-hover)' }}
              content={<ChartTooltip />}
            />
            <Bar dataKey="bytes" radius={[0, 4, 4, 0]} maxBarSize={22} minPointSize={2}>
              {summary.buckets.map((bucket) => (
                <Cell key={bucket.key} fill={bucket.color} />
              ))}
            </Bar>
          </BarChart>
        </ResponsiveContainer>
      </div>

      {/* Hairline breakdown rows (tabular numerals, zero pills) */}
      <div className="border-t border-[var(--rf-outline)] divide-y divide-[var(--rf-outline)]/60">
        {summary.buckets.map((bucket) => (
          <div
            key={bucket.key}
            className="px-4 py-2 flex items-center justify-between gap-4 text-[13px]"
          >
            <div className="flex items-center gap-2.5 min-w-0">
              <span
                aria-hidden="true"
                className="w-2.5 h-2.5 rounded-[2px] shrink-0"
                style={{ backgroundColor: bucket.color }}
              />
              <span className="font-medium text-[var(--rf-ink)] truncate">{bucket.label}</span>
              <span className="text-[12px] text-[var(--rf-ink-subtle)] tabular-nums">
                {bucket.count} {bucket.count === 1 ? 'file' : 'files'}
              </span>
            </div>
            <div className="flex items-center gap-4 shrink-0 tabular-nums font-mono text-[12px]">
              <span className="text-[var(--rf-ink-subtle)] w-11 text-right">{bucket.percent}%</span>
              <span className="text-[var(--rf-ink)] font-medium w-[70px] text-right">
                {formatBytes(bucket.bytes)}
              </span>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
