import { AlertTriangle, ArrowRight, BarChart3, Bell, Bot, FileText, Filter, Search, X } from 'lucide-react';

import { Link } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Empty, EmptyDescription, EmptyTitle } from '@/components/ui/empty';
import { InputGroup, InputGroupAddon, InputGroupInput } from '@/components/ui/input-group';
import { Label } from '@/components/ui/label';
import {
    Pagination,
    PaginationContent,
    PaginationItem,
    PaginationLink,
    PaginationNext,
    PaginationPrevious,
} from '@/components/ui/pagination';
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { cn } from '@/lib/utils';

interface Stats {
    total_analyzed: number;
    anomalies_found: number;
    active_alerts: number;
    compliance_rate: number;
}

interface FeedCoverage {
    rows_listed: number;
    notices_loaded: number;
    rows_unreadable: number;
    details_not_requested: number;
}

interface CrawlResult {
    demo: boolean;
    total_analyzed: number;
    total_unchanged: number;
    total_anomalies: number;
    coverage: {
        open_opportunities: FeedCoverage | null;
        recent_awards: FeedCoverage | null;
    } | null;
}

function describeFeed(label: string, feed: FeedCoverage | null): string {
    if (!feed) return `${label}: listing unavailable`;
    const details = [`${feed.notices_loaded}/${feed.rows_listed} loaded`];
    if (feed.rows_unreadable > 0) details.push(`${feed.rows_unreadable} unreadable`);
    if (feed.details_not_requested > 0) details.push(`${feed.details_not_requested} beyond the detail limit`);
    return `${label}: ${details.join(', ')}`;
}

interface AnalysisListItem {
    id: number;
    contract_id: string;
    contract_description: string;
    contract_amount: number;
    agency: string;
    source: string;
    status: string;
    anomalies_count: number;
    final_risk_score: number;
    alert_triggered: boolean;
    created_at: string;
}

interface Filters {
    q: string;
    agency: string;
    min_risk: number | null;
    alerted_only: boolean;
}

const EMPTY_FILTERS: Filters = {
    q: '',
    agency: '',
    min_risk: null,
    alerted_only: false,
};

const ITEMS_PER_PAGE = 10;

async function fetchStatsData(): Promise<Stats> {
    const res = await fetch('/api/stats');
    if (!res.ok) throw new Error('Dashboard data unavailable');
    return res.json();
}

async function fetchAnalysesData(filters: Filters): Promise<AnalysisListItem[]> {
    const params = new URLSearchParams();
    if (filters.q.trim()) params.set('q', filters.q.trim());
    if (filters.agency.trim()) params.set('agency', filters.agency.trim());
    if (filters.min_risk !== null) params.set('min_risk', String(filters.min_risk));
    if (filters.alerted_only) params.set('alerted_only', 'true');
    params.set('limit', '500');
    const qs = params.toString();
    const res = await fetch(`/api/analyses?${qs}`);
    if (!res.ok) throw new Error('Dashboard data unavailable');
    return res.json();
}

async function fetchAgencies(): Promise<string[]> {
    try {
        const res = await fetch('/api/analytics/cohorts');
        const data = await res.json();
        if (data?.cohorts) {
            return data.cohorts.map((c: { agency: string }) => c.agency).filter(Boolean);
        }
    } catch {
        /* ignore */
    }
    return [];
}

export default function Dashboard({ demo }: { demo: boolean }) {
    const [crawling, setCrawling] = useState(false);
    const [crawlStatus, setCrawlStatus] = useState('');
    const [dataError, setDataError] = useState(false);
    const [liveStatus, setLiveStatus] = useState<'offline' | 'reconnecting' | 'live'>('offline');
    const [latestAlert, setLatestAlert] = useState<null | {
        contract_id?: string;
        description?: string;
        agency?: string;
        final_risk_score?: number;
    }>(null);
    const [analyses, setAnalyses] = useState<AnalysisListItem[]>([]);
    const [agencies, setAgencies] = useState<string[]>([]);
    const [stats, setStats] = useState<Stats>({
        total_analyzed: 0,
        anomalies_found: 0,
        active_alerts: 0,
        compliance_rate: 0,
    });
    const [page, setPage] = useState(1);
    const [filters, setFilters] = useState<Filters>(EMPTY_FILTERS);
    const [searchInput, setSearchInput] = useState('');
    const [agencyInput, setAgencyInput] = useState('');

    useEffect(() => {
        let cancelled = false;
        async function loadDashboard() {
            try {
                const [statsData, analysesData] = await Promise.all([fetchStatsData(), fetchAnalysesData(filters)]);
                if (!cancelled) {
                    setDataError(false);
                    setStats(statsData);
                    setAnalyses(analysesData);
                }
            } catch (error) {
                setDataError(true);
                console.error(error);
            }
        }
        void loadDashboard();
        return () => {
            cancelled = true;
        };
    }, [filters]);

    // Load agency list once on mount.
    useEffect(() => {
        let cancelled = false;
        async function load() {
            const list = await fetchAgencies();
            if (!cancelled) setAgencies(list);
        }
        void load();
        return () => {
            cancelled = true;
        };
    }, []);

    /**
     * WebSocket subscription: stream live alert events into the page.
     * The server publishes high-risk procurements (final_risk_score >= 4
     * or IIUEEU Illegal/Excessive/Unconscionable) to /ws/alerts. We
     * refresh stats + the table as each event arrives so operators do
     * not have to manually re-poll.
     */
    useEffect(() => {
        if (typeof window === 'undefined') return;
        let stopped = false;
        let socket: WebSocket | null = null;
        let reconnectTimer: ReturnType<typeof setTimeout> | null = null;

        function connect() {
            if (stopped) return;
            setLiveStatus('reconnecting');
            socket = new WebSocket('/ws/alerts');
            socket.onopen = () => {
                setLiveStatus('live');
            };
            socket.onmessage = async (event) => {
                try {
                    const envelope = JSON.parse(event.data) as {
                        channel: string;
                        event: {
                            kind: string;
                            contract_id?: string;
                            description?: string;
                            agency?: string;
                            final_risk_score?: number;
                        };
                    };
                    if (envelope?.event?.kind !== 'alert_triggered') return;
                    // Show a transient banner with the new alert's headline.
                    setLatestAlert({
                        contract_id: envelope.event.contract_id,
                        description: envelope.event.description,
                        agency: envelope.event.agency,
                        final_risk_score: envelope.event.final_risk_score,
                    });
                    // Refresh dashboard data so the new alert row appears.
                    const [statsData, analysesData] = await Promise.all([fetchStatsData(), fetchAnalysesData(filters)]);
                    setDataError(false);
                    setStats(statsData);
                    setAnalyses(analysesData);
                } catch (err) {
                    console.error('ws message error', err);
                }
            };
            socket.onclose = () => {
                if (stopped) return;
                // Backoff reconnect so the dashboard recovers when the API
                // server restarts.
                reconnectTimer = setTimeout(connect, 2000);
            };
            socket.onerror = () => {
                try {
                    socket?.close();
                } catch {}
            };
        }

        connect();

        return () => {
            stopped = true;
            if (reconnectTimer) clearTimeout(reconnectTimer);
            if (socket) {
                socket.onclose = null;
                socket.close();
            }
        };
    }, [filters]);

    const triggerCrawl = async () => {
        setCrawling(true);
        setCrawlStatus(demo ? 'Scanning sample notices…' : 'Scanning PhilGEPS for anomalies...');
        try {
            const res = await fetch('/api/crawl', { method: 'POST' });
            if (res.status === 502) {
                setCrawlStatus('Scan failed: no usable PhilGEPS notices were received. Try again later.');
                return;
            }
            if (!res.ok) throw new Error(`Crawl failed: ${res.status}`);
            const data: CrawlResult = await res.json();
            const summary = [
                `Analyzed ${data.total_analyzed} ${data.demo ? 'demo ' : ''}notices — found ${data.total_anomalies} anomalies.`,
            ];
            if (data.total_unchanged > 0) summary.push(`Skipped ${data.total_unchanged} unchanged notices.`);
            if (data.coverage) {
                const { open_opportunities: open, recent_awards: awards } = data.coverage;
                const partial = [open, awards].some((feed) => !feed || feed.notices_loaded < feed.rows_listed);
                const scope = partial ? 'Partial PhilGEPS scan (first pages)' : 'PhilGEPS first pages';
                summary.push(
                    `${scope} — ${describeFeed('Open opportunities', open)}; ${describeFeed('Recent awards', awards)}.`,
                );
            }
            setCrawlStatus(summary.join(' '));
            try {
                const [statsData, analysesData] = await Promise.all([fetchStatsData(), fetchAnalysesData(filters)]);
                setDataError(false);
                setStats(statsData);
                setAnalyses(analysesData);
                setPage(1);
            } catch (error) {
                console.error('Failed to refresh dashboard after crawl', error);
            }
        } catch {
            setCrawlStatus('Could not finish the scan. Try again later.');
        } finally {
            setCrawling(false);
        }
    };

    const applyFilters = () => {
        setFilters({
            q: searchInput,
            agency: agencyInput,
            min_risk: filters.min_risk,
            alerted_only: filters.alerted_only,
        });
        setPage(1);
    };

    const clearFilters = () => {
        setSearchInput('');
        setAgencyInput('');
        setFilters(EMPTY_FILTERS);
        setPage(1);
    };

    const hasActiveFilters =
        filters.q !== '' || filters.agency !== '' || filters.min_risk !== null || filters.alerted_only;

    // Pagination
    const totalPages = Math.ceil(analyses.length / ITEMS_PER_PAGE);
    const paginatedAnalyses = analyses.slice((page - 1) * ITEMS_PER_PAGE, page * ITEMS_PER_PAGE);

    return (
        <div className="min-h-screen bg-background p-6">
            {/* Header */}
            <header className="mb-8">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <h1 className="text-2xl font-semibold flex items-center gap-3">
                        <img src="/logo.png" alt="ProcuGents" width={32} height={32} className="h-8 w-auto" />
                        ProcuGents
                    </h1>
                    <div className="flex items-center gap-2">
                        <Link href="/analytics">
                            <Button variant="ghost" size="sm">
                                <BarChart3 data-icon />
                                Analytics
                            </Button>
                        </Link>
                        <Link href="/alerts">
                            <Button variant="outline" size="sm">
                                <Bell data-icon />
                                Alerts
                                {stats.active_alerts > 0 && (
                                    <Badge variant="destructive" className="ml-1 h-5 px-1.5 text-xs">
                                        {stats.active_alerts}
                                    </Badge>
                                )}
                            </Button>
                        </Link>
                    </div>
                </div>
                <p className="text-muted-foreground mt-1">
                    Automated Philippine Government Procurement Anomaly Detection
                </p>
            </header>

            {dataError && (
                <p role="alert">Unable to refresh dashboard data. Check the database connection and reload.</p>
            )}
            {/* Stats Cards */}
            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4 mb-8">
                <Card>
                    <CardHeader className="pb-2">
                        <CardDescription className="text-xs uppercase flex items-center gap-2">
                            <FileText className="size-3" /> Contracts Analyzed
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <div className="text-3xl font-bold">{stats.total_analyzed}</div>
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader className="pb-2">
                        <CardDescription className="text-xs uppercase flex items-center gap-2">
                            <FileText className="size-3 text-destructive" /> Anomalies Found
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <div className="text-3xl font-bold text-destructive">{stats.anomalies_found}</div>
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader className="pb-2">
                        <CardDescription className="text-xs uppercase">Active Alerts</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <div className="text-3xl font-bold text-amber-500">{stats.active_alerts}</div>
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader className="pb-2">
                        <CardDescription className="text-xs uppercase">Compliance Rate</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <div className="text-3xl font-bold text-green-500">{stats.compliance_rate}%</div>
                    </CardContent>
                </Card>
            </div>

            {/* Auto-Crawl Card */}
            <Card className="mb-8">
                <CardHeader>
                    <CardTitle className="flex items-center gap-2">
                        <Bot className="size-5" /> Automated Detection
                    </CardTitle>
                    <CardDescription>
                        {demo
                            ? 'Demo mode uses six sample notices. Running a scan saves sample analyses and alerts.'
                            : 'Scan PhilGEPS notices for procurement anomalies.'}
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <div className="flex flex-wrap items-center gap-4">
                        <Button onClick={triggerCrawl} disabled={crawling} size="lg">
                            {crawling ? (
                                <span className="flex items-center gap-2">
                                    <Bot className="size-4 animate-pulse" /> Scanning...
                                </span>
                            ) : (
                                <span className="flex items-center gap-2">
                                    <Bot className="size-4" /> Start Auto-Detection
                                </span>
                            )}
                        </Button>
                        <span role="status" className={cn('text-sm text-muted-foreground', !crawlStatus && 'sr-only')}>
                            {crawlStatus}
                        </span>
                        {/* Live status indicator for the WebSocket */}
                        <span
                            className={
                                'ml-auto inline-flex items-center gap-2 text-xs uppercase ' +
                                (liveStatus === 'live'
                                    ? 'text-green-500'
                                    : liveStatus === 'reconnecting'
                                      ? 'text-amber-500'
                                      : 'text-muted-foreground')
                            }
                            data-testid="ws-status"
                        >
                            <span
                                aria-hidden
                                className={cn(
                                    'inline-block rounded-full',
                                    liveStatus === 'live'
                                        ? 'bg-green-500'
                                        : liveStatus === 'reconnecting'
                                          ? 'bg-amber-500 animate-pulse'
                                          : 'bg-muted',
                                )}
                            />
                            {liveStatus === 'live'
                                ? 'Live'
                                : liveStatus === 'reconnecting'
                                  ? 'Reconnecting\u2026'
                                  : 'Offline'}
                        </span>
                    </div>
                </CardContent>
            </Card>

            {/* Live alert banner -- shown briefly after a WS push */}
            {latestAlert && (
                <Alert className="mb-6 border-destructive/50 bg-destructive/10">
                    <AlertTriangle className="size-4 text-destructive" />
                    <AlertDescription className="flex items-center justify-between gap-4">
                        <span>
                            <strong className="font-mono">{latestAlert.contract_id}</strong> flagged{' '}
                            {latestAlert.description} ({latestAlert.agency || 'agency n/a'})
                            <span className="ml-2 text-xs uppercase">
                                <Badge variant="destructive" className="ml-1">
                                    {latestAlert.final_risk_score}/5
                                </Badge>
                            </span>
                        </span>
                        <Button variant="ghost" size="sm" onClick={() => setLatestAlert(null)}>
                            <X className="size-3" />
                        </Button>
                    </AlertDescription>
                </Alert>
            )}

            {/* History Table */}
            <Card>
                <CardHeader>
                    <CardTitle className="flex flex-wrap items-center justify-between gap-3">
                        <span className="flex items-center gap-2">
                            <Filter className="size-4" />
                            Contract History
                        </span>
                        {hasActiveFilters && (
                            <Button variant="ghost" size="sm" onClick={clearFilters} className="text-xs">
                                <X className="size-3 mr-1" /> Clear filters
                            </Button>
                        )}
                    </CardTitle>
                    <CardDescription>
                        {hasActiveFilters
                            ? `${analyses.length} matching contracts (filtered)`
                            : `${analyses.length} contracts analyzed — click to view details`}
                    </CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    {/* Filter bar */}
                    <div className="flex flex-wrap items-end gap-3 p-3 bg-muted/30 rounded-lg">
                        <div className="flex-1 min-w-50">
                            <Label className="text-xs text-muted-foreground mb-1 block">Search ID / description</Label>
                            <InputGroup className="h-8">
                                <InputGroupAddon>
                                    <Search className="size-3 text-muted-foreground" />
                                </InputGroupAddon>
                                <InputGroupInput
                                    placeholder="e.g. NBCC-2024 or 'chairs'"
                                    value={searchInput}
                                    onChange={(e) => {
                                        setSearchInput(e.target.value);
                                        if (e.target.value === '') {
                                            setFilters((prev) => ({ ...prev, q: '' }));
                                        }
                                    }}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Enter') applyFilters();
                                    }}
                                />
                            </InputGroup>
                        </div>
                        <div className="flex-1 min-w-50">
                            <Label className="text-xs text-muted-foreground mb-1 block">Agency</Label>
                            <Select
                                value={agencyInput || null}
                                onValueChange={(v) => {
                                    const val = v ?? '';
                                    setAgencyInput(val);
                                    setFilters((prev) => ({ ...prev, agency: val }));
                                }}
                            >
                                <SelectTrigger className="w-full h-8 text-sm">
                                    <SelectValue placeholder="All agencies" />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectGroup>
                                        <SelectItem value={null}>All agencies</SelectItem>
                                        {agencies.map((a) => (
                                            <SelectItem key={a} value={a}>
                                                {a}
                                            </SelectItem>
                                        ))}
                                    </SelectGroup>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="min-w-40">
                            <Label className="text-xs text-muted-foreground mb-1 block">Min. Risk</Label>
                            <Select
                                value={filters.min_risk !== null ? String(filters.min_risk) : null}
                                onValueChange={(v) => {
                                    setFilters((prev) => ({
                                        ...prev,
                                        min_risk: v === null ? null : Number(v),
                                    }));
                                }}
                            >
                                <SelectTrigger className="w-full h-8 text-sm">
                                    <SelectValue placeholder="Any" />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectGroup>
                                        <SelectItem value={null}>Any</SelectItem>
                                        <SelectItem value="1">1+</SelectItem>
                                        <SelectItem value="2">2+</SelectItem>
                                        <SelectItem value="3">3+</SelectItem>
                                        <SelectItem value="4">4+</SelectItem>
                                        <SelectItem value="5">5</SelectItem>
                                    </SelectGroup>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex items-end gap-2 pb-px">
                            <div className="flex items-center gap-2 h-8">
                                <Switch
                                    id="alerted-only"
                                    checked={filters.alerted_only}
                                    onCheckedChange={(checked) => {
                                        setFilters((prev) => ({ ...prev, alerted_only: checked }));
                                    }}
                                />
                                <Label htmlFor="alerted-only" className="text-xs cursor-pointer">
                                    Alerts only
                                </Label>
                            </div>
                        </div>
                    </div>

                    {analyses.length === 0 ? (
                        <Empty className="min-h-75">
                            <EmptyTitle>
                                {hasActiveFilters ? 'No contracts match your filters' : 'No contracts analyzed yet'}
                            </EmptyTitle>
                            <EmptyDescription>
                                {hasActiveFilters
                                    ? 'Try clearing or loosening your filters above.'
                                    : 'Start auto-detection to analyze PhilGEPS procurements.'}
                            </EmptyDescription>
                        </Empty>
                    ) : (
                        <>
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>Contract ID</TableHead>
                                        <TableHead>Agency</TableHead>
                                        <TableHead>Source</TableHead>
                                        <TableHead>Description</TableHead>
                                        <TableHead>Amount</TableHead>
                                        <TableHead>Risk</TableHead>
                                        <TableHead>Status</TableHead>
                                        <TableHead>Anomalies</TableHead>
                                        <TableHead></TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {paginatedAnalyses.map((a) => (
                                        <TableRow key={a.id}>
                                            <TableCell className="font-medium">
                                                <Link
                                                    href={`/contracts/${a.id}`}
                                                    className="hover:underline flex items-center gap-2"
                                                >
                                                    {a.contract_id}
                                                    {a.anomalies_count > 0 && <ArrowRight className="size-3" />}
                                                </Link>
                                            </TableCell>
                                            <TableCell>{a.agency || '-'}</TableCell>
                                            <TableCell>
                                                {a.source ? <Badge variant="outline">{a.source}</Badge> : '-'}
                                            </TableCell>
                                            <TableCell>{a.contract_description}</TableCell>
                                            <TableCell>PHP {a.contract_amount?.toLocaleString()}</TableCell>
                                            <TableCell>
                                                <Badge
                                                    variant={
                                                        a.final_risk_score >= 4
                                                            ? 'destructive'
                                                            : a.final_risk_score >= 3
                                                              ? 'secondary'
                                                              : 'outline'
                                                    }
                                                    className="font-mono"
                                                >
                                                    {a.final_risk_score ?? 1}/5
                                                </Badge>
                                            </TableCell>
                                            <TableCell>
                                                {a.alert_triggered ? (
                                                    <Badge variant="destructive">Alert</Badge>
                                                ) : (
                                                    <Badge variant="outline" className="text-green-500">
                                                        Clean
                                                    </Badge>
                                                )}
                                            </TableCell>
                                            <TableCell>
                                                {a.anomalies_count > 0 ? (
                                                    <Badge variant="secondary">{a.anomalies_count}</Badge>
                                                ) : (
                                                    <span className="text-xs text-muted-foreground">—</span>
                                                )}
                                            </TableCell>
                                            <TableCell>
                                                <Link href={`/contracts/${a.id}`}>
                                                    <Button variant="ghost" size="sm">
                                                        View
                                                    </Button>
                                                </Link>
                                            </TableCell>
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>

                            {/* Pagination */}
                            {totalPages > 1 && (
                                <div className="mt-4">
                                    <Pagination>
                                        <PaginationContent>
                                            <PaginationItem>
                                                <PaginationPrevious
                                                    onClick={() => setPage((p) => Math.max(1, p - 1))}
                                                    className={
                                                        page === 1 ? 'pointer-events-none opacity-50' : 'cursor-pointer'
                                                    }
                                                />
                                            </PaginationItem>
                                            {Array.from({ length: Math.min(5, totalPages) }, (_, i) => {
                                                const pageNum = i + 1;
                                                return (
                                                    <PaginationItem key={pageNum}>
                                                        <PaginationLink
                                                            onClick={() => setPage(pageNum)}
                                                            isActive={page === pageNum}
                                                        >
                                                            {pageNum}
                                                        </PaginationLink>
                                                    </PaginationItem>
                                                );
                                            })}
                                            <PaginationItem>
                                                <PaginationNext
                                                    onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
                                                    className={
                                                        page === totalPages
                                                            ? 'pointer-events-none opacity-50'
                                                            : 'cursor-pointer'
                                                    }
                                                />
                                            </PaginationItem>
                                        </PaginationContent>
                                    </Pagination>
                                    <p className="text-sm text-muted-foreground text-center mt-2">
                                        Page {page} of {totalPages}
                                    </p>
                                </div>
                            )}
                        </>
                    )}
                </CardContent>
            </Card>
        </div>
    );
}
