import { useQuery } from "@tanstack/react-query";
import { useState, type FormEvent, type ReactNode } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { endpoints, type LibraryEntry } from "@/lib/api";
import styles from "./LibraryPage.module.css";

const PAGE_SIZE = 60;

const SOURCE_LABELS: Record<string, string> = { plex: "Plex", jellyfin: "Jellyfin" };

export function LibraryPage() {
  const [params, setParams] = useSearchParams();
  const mediaType = params.get("type") ?? "all";
  const source = params.get("source") ?? "all";
  const page = Math.max(1, Number(params.get("page")) || 1);
  const queryText = params.get("q") ?? "";
  const [searchInput, setSearchInput] = useState(queryText);

  const updateParams = (changes: Record<string, string | null>) => {
    setParams(
      (prev) => {
        const next = new URLSearchParams(prev);
        for (const [key, value] of Object.entries(changes)) {
          if (value) next.set(key, value);
          else next.delete(key);
        }
        return next;
      },
      { replace: true },
    );
  };

  const query = useQuery({
    queryKey: ["library-items", mediaType, source, queryText, page],
    queryFn: () =>
      endpoints.libraryItems({
        media_type: mediaType === "all" ? undefined : mediaType,
        source: source === "all" ? undefined : source,
        q: queryText.trim() || undefined,
        limit: PAGE_SIZE,
        offset: (page - 1) * PAGE_SIZE,
      }),
  });

  const items = query.data?.items ?? [];
  const total = query.data?.total ?? 0;
  const pageCount = Math.max(1, Math.ceil(total / PAGE_SIZE));

  const submitSearch = (e: FormEvent) => {
    e.preventDefault();
    updateParams({ q: searchInput.trim(), page: null });
  };

  const clearSearch = () => {
    setSearchInput("");
    updateParams({ q: null, page: null });
  };

  return (
    <div className={styles.page}>
      <form className={styles.search} onSubmit={submitSearch}>
        <input
          value={searchInput}
          onChange={(e) => setSearchInput(e.target.value)}
          placeholder="搜索影视库…"
          aria-label="搜索影视库"
        />
        <button type="submit" className="btn">
          搜索
        </button>
        {queryText && (
          <button type="button" className="btn ghost" onClick={clearSearch}>
            清除
          </button>
        )}
      </form>

      <div className={styles.toolbar}>
        <div className={styles.tabs}>
          {(["all", "movie", "tv"] as const).map((v) => (
            <button
              key={v}
              type="button"
              className={mediaType === v ? styles.active : undefined}
              onClick={() => updateParams({ type: v === "all" ? null : v, page: null })}
            >
              {v === "all" ? "全部" : v === "movie" ? "电影" : "电视剧"}
            </button>
          ))}
        </div>
        <div className={styles.tabs}>
          {(["all", "plex", "jellyfin"] as const).map((v) => (
            <button
              key={v}
              type="button"
              className={source === v ? styles.active : undefined}
              onClick={() => updateParams({ source: v === "all" ? null : v, page: null })}
            >
              {v === "all" ? "全部源" : SOURCE_LABELS[v]}
            </button>
          ))}
        </div>
        {query.data && <span className="notice">共 {total} 部</span>}
      </div>

      {query.isLoading && <p className="notice">加载中…</p>}
      {query.isError && (
        <p className={styles.error}>{(query.error as Error).message || "加载失败"}</p>
      )}
      {!query.isLoading && !query.isError && items.length === 0 && (
        <p className="notice">
          {queryText ? "没有找到相关结果" : "暂无数据，请先在「维护」里运行「同步影视库目录」。"}
        </p>
      )}

      <div className={styles.grid}>
        {items.map((item, i) => (
          <LibraryCard key={`${page}-${i}`} item={item} />
        ))}
      </div>

      {pageCount > 1 && (
        <div className={styles.pager}>
          <button
            type="button"
            className="btn ghost"
            disabled={page <= 1}
            onClick={() => updateParams({ page: String(page - 1) })}
          >
            上一页
          </button>
          <span className="notice">
            第 {page} / {pageCount} 页
          </span>
          <button
            type="button"
            className="btn ghost"
            disabled={page >= pageCount}
            onClick={() => updateParams({ page: String(page + 1) })}
          >
            下一页
          </button>
        </div>
      )}
    </div>
  );
}

function LibraryCard({ item }: { item: LibraryEntry }) {
  const detailTo = item.tmdb_id ? `/media/${item.media_type}/${item.tmdb_id}` : null;
  const fallbackUrl = item.sources.find((s) => s.web_url)?.web_url;
  const [posterFailed, setPosterFailed] = useState(false);

  const poster = item.poster_url && !posterFailed ? (
    <img
      src={item.poster_url}
      alt={item.title}
      loading="lazy"
      onError={() => setPosterFailed(true)}
    />
  ) : (
    <div className={styles.placeholder}>无封面</div>
  );

  const wrap = (children: ReactNode) => {
    if (detailTo) {
      return (
        <Link to={detailTo} className={styles.poster}>
          {children}
        </Link>
      );
    }
    if (fallbackUrl) {
      return (
        <a href={fallbackUrl} target="_blank" rel="noreferrer" className={styles.poster}>
          {children}
        </a>
      );
    }
    return <div className={styles.poster}>{children}</div>;
  };

  return (
    <article className={styles.card}>
      {wrap(
        <>
          {poster}
          <span className={styles.typeBadge}>{item.media_type === "tv" ? "剧集" : "电影"}</span>
        </>,
      )}
      <div className={styles.meta}>
        <h3>{detailTo ? <Link to={detailTo}>{item.title}</Link> : item.title}</h3>
        {item.year ? <p className={styles.facts}>{item.year}</p> : null}
        <div className={styles.sources}>
          {item.sources.map((s) =>
            s.web_url ? (
              <a
                key={s.source}
                href={s.web_url}
                target="_blank"
                rel="noreferrer"
                className={`${styles.source} ${styles[s.source] ?? ""}`}
                title={`在 ${SOURCE_LABELS[s.source] ?? s.source} 中查看`}
              >
                {SOURCE_LABELS[s.source] ?? s.source} ↗
              </a>
            ) : (
              <span key={s.source} className={`${styles.source} ${styles[s.source] ?? ""}`}>
                {SOURCE_LABELS[s.source] ?? s.source}
              </span>
            ),
          )}
        </div>
      </div>
    </article>
  );
}
