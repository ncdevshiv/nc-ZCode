//! `zvec` service — local vector store (zvec-rust + self-hosted EmbeddingGemma).
//! Contract mirrors `native/crates/nc-code-services-zvec/src/handoff.rs` and
//! `specs/zvec-vector-store.md` §2.

import type { Event } from "@zcode/rpc";
import { ServiceChannels } from "@zcode/shared";
import { createServiceDescriptor } from "../descriptors.js";

export interface ZvecDocumentInput {
  readonly id: string;
  readonly text: string;
  /** Arbitrary metadata object; known keys map to typed columns, the whole object
   * is stored losslessly and returned on search/fetch. */
  readonly metadata?: Record<string, unknown>;
}

export interface ZvecUpsertInput {
  readonly collection: string;
  readonly documents: readonly ZvecDocumentInput[];
}

export interface ZvecSearchInput {
  readonly collection: string;
  readonly query: string;
  readonly topK?: number;
}

export interface ZvecIdsInput {
  readonly collection: string;
  readonly ids: readonly string[];
}

export interface ZvecCollectionRefInput {
  readonly name: string;
}

export interface ZvecCreateCollectionInput {
  readonly name: string;
  readonly dimension?: number;
}

export interface ZvecSearchHit {
  readonly id: string;
  readonly score: number;
  readonly text: string;
  readonly metadata: unknown;
}

export interface ZvecCollectionSummary {
  readonly name: string;
  readonly docs: number;
  readonly dimension: number;
  readonly metric: string;
}

export interface ZvecEmbeddingStatus {
  readonly model: string;
  /** `ready` | `unavailable` */
  readonly status: string;
  readonly dimension?: number;
  readonly reason?: string;
}

export interface ZvecStatus {
  readonly enabled: boolean;
  /** `desktop` | `desktop_only` */
  readonly runtime: string;
  readonly embedding: ZvecEmbeddingStatus;
  readonly collections: readonly ZvecCollectionSummary[];
}

export interface IZvecService {
  readonly onDidChange: Event<unknown>;
  getStatus(): Promise<ZvecStatus>;
  createCollection(input: ZvecCreateCollectionInput): Promise<ZvecCollectionSummary>;
  listCollections(): Promise<readonly ZvecCollectionSummary[]>;
  describeCollection(input: ZvecCollectionRefInput): Promise<ZvecCollectionSummary>;
  dropCollection(input: ZvecCollectionRefInput): Promise<{ dropped: boolean }>;
  upsert(input: ZvecUpsertInput): Promise<{ upserted: number }>;
  search(input: ZvecSearchInput): Promise<readonly ZvecSearchHit[]>;
  fts(input: ZvecSearchInput): Promise<readonly ZvecSearchHit[]>;
  hybrid(input: ZvecSearchInput): Promise<readonly ZvecSearchHit[]>;
  fetch(input: ZvecIdsInput): Promise<readonly ZvecSearchHit[]>;
  deleteDocs(input: ZvecIdsInput): Promise<{ deleted: number }>;
  stats(input: ZvecCollectionRefInput): Promise<ZvecCollectionSummary>;
}

export const IZvecService = createServiceDescriptor<IZvecService>(ServiceChannels.Zvec);
