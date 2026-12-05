import {
  Area,
  CartesianGrid,
  ComposedChart,
  Line,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
  type TooltipContentProps,
} from "recharts";
import type { DailyPoint, Month } from "../../api/generated";
import { formatMoney } from "../../lib/money";
import { addMonths, daysInMonth, shortMonth } from "../../lib/month";

function LineKey({ color, dashed = false }: { color: string; dashed?: boolean }) {
  return (
    <svg width="14" height="4" aria-hidden="true" className="shrink-0">
      <line
        x1="0"
        y1="2"
        x2="14"
        y2="2"
        stroke={color}
        strokeWidth="2"
        strokeLinecap="round"
        strokeDasharray={dashed ? "3 3" : undefined}
      />
    </svg>
  );
}

export function ChartLegend({ month, budget }: { month: Month; budget: number }) {
  return (
    <ul className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted">
      <li className="flex items-center gap-1.5">
        <LineKey color="var(--chart-this)" />
        {shortMonth(month)}
      </li>
      <li className="flex items-center gap-1.5">
        <LineKey color="var(--chart-last)" />
        {shortMonth(addMonths(month, -1))}
      </li>
      {budget > 0 && (
        <li className="flex items-center gap-1.5">
          <LineKey color="var(--chart-budget)" dashed />
          Budget {formatMoney(budget, "whole")}
        </li>
      )}
    </ul>
  );
}

function ChartTooltip({ active, payload, label, month }: TooltipContentProps & { month: Month }) {
  if (!active || payload.length === 0) return null;
  const point = payload[0]?.payload as DailyPoint | undefined;
  if (!point) return null;
  const rows = [
    { name: shortMonth(month), value: point.this_month, color: "var(--chart-this)" },
    { name: shortMonth(addMonths(month, -1)), value: point.last_month, color: "var(--chart-last)" },
  ];
  return (
    <div className="rounded-lg border border-border bg-surface px-3 py-2 text-xs shadow-lg">
      <p className="mb-1 text-muted">Through day {String(label)}</p>
      {rows.map((row) =>
        row.value === null ? null : (
          <p key={row.name} className="flex items-center gap-2">
            <LineKey color={row.color} />
            <span className="font-semibold text-text tnum">{formatMoney(row.value, "whole")}</span>
            <span className="text-muted">{row.name}</span>
          </p>
        ),
      )}
    </div>
  );
}

function niceTicks(max: number): number[] {
  const rough = Math.max(max, 1) / 4;
  const magnitude = 10 ** Math.floor(Math.log10(rough));
  const step = ([1, 2, 2.5, 5, 10].find((m) => m * magnitude >= rough) ?? 10) * magnitude;
  return Array.from({ length: Math.ceil(max / step) + 1 }, (_, i) => i * step);
}

function EndDot({
  cx,
  cy,
  index,
  lastIndex,
}: {
  cx: number | undefined;
  cy: number | undefined;
  index: number;
  lastIndex: number;
}) {
  if (index !== lastIndex || cx === undefined || cy === undefined) return null;
  return <circle cx={cx} cy={cy} r={4.5} fill="var(--chart-this)" stroke="var(--surface)" strokeWidth={2} />;
}

export function SpendChart({ data, month, budget }: { data: DailyPoint[]; month: Month; budget: number }) {
  const lastIndex = data.reduce((last, d, i) => (d.this_month === null ? last : i), -1);
  const max = Math.max(budget, ...data.map((d) => Math.max(d.this_month ?? 0, d.last_month ?? 0)));
  const days = daysInMonth(month);
  const yTicks = niceTicks(max * 1.05);
  const ticks = [1, 8, 15, 22, days];

  return (
    <div className="h-60 w-full sm:h-72" role="img" aria-label="Cumulative spending this month against last month">
      <ResponsiveContainer width="100%" height="100%">
        <ComposedChart data={data} margin={{ top: 12, right: 12, bottom: 0, left: 0 }}>
          <CartesianGrid vertical={false} stroke="var(--chart-grid)" />
          <XAxis
            dataKey="day"
            type="number"
            domain={[1, days]}
            ticks={ticks}
            tickLine={false}
            axisLine={{ stroke: "var(--chart-axis)" }}
            tick={{ fill: "var(--muted)", fontSize: 11 }}
            tickFormatter={(day: number) => `${shortMonth(month)} ${day}`}
          />
          <YAxis
            width={52}
            domain={[0, yTicks.at(-1) ?? 0]}
            ticks={yTicks}
            tickLine={false}
            axisLine={false}
            tick={{ fill: "var(--muted)", fontSize: 11 }}
            tickFormatter={(value: number) => formatMoney(value, "compact")}
          />
          <Tooltip
            cursor={{ stroke: "var(--chart-axis)", strokeWidth: 1 }}
            content={(props) => <ChartTooltip {...props} month={month} />}
          />
          {budget > 0 && (
            <ReferenceLine y={budget} stroke="var(--chart-budget)" strokeDasharray="5 4" strokeWidth={1.5} />
          )}
          <Line
            dataKey="last_month"
            stroke="var(--chart-last)"
            strokeWidth={2}
            dot={false}
            activeDot={{ r: 4, stroke: "var(--surface)", strokeWidth: 2 }}
            isAnimationActive={false}
            connectNulls={false}
          />
          <Area
            dataKey="this_month"
            stroke="var(--chart-this)"
            strokeWidth={2}
            fill="var(--chart-this)"
            fillOpacity={0.1}
            dot={(props) => (
              <EndDot key={props.index} cx={props.cx} cy={props.cy} index={props.index} lastIndex={lastIndex} />
            )}
            activeDot={{ r: 4.5, stroke: "var(--surface)", strokeWidth: 2 }}
            isAnimationActive={false}
            connectNulls={false}
          />
        </ComposedChart>
      </ResponsiveContainer>
    </div>
  );
}
