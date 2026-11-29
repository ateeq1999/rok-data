/** A broken validation rule of one field, as the API reports it. */
export type FieldIssue = {
  code: string
  message: string
  params?: Record<string, unknown>
}

/** The broken rules of a rejected body, by field path. */
export type FieldDetails = Record<string, FieldIssue[]>

/**
 * Any answer that is not a success, and a request that never reached the
 * API (`status` 0, `code` "network_error"). A `422`'s `details` holds the
 * broken rules by field.
 */
export class ApiError extends Error {
  readonly status: number
  readonly code: string
  readonly details?: FieldDetails
  /**
   * The `Idempotency-Key` the failed call sent, when its operation takes
   * one. A retry passes it again (`{ idempotencyKey: error.idempotencyKey }`),
   * and the API answers it with the first request's answer instead of
   * running the request twice.
   */
  readonly idempotencyKey?: string

  constructor(
    status: number,
    code: string,
    message: string,
    details?: FieldDetails,
    idempotencyKey?: string
  ) {
    super(message)
    this.name = "ApiError"
    this.status = status
    this.code = code
    this.details = details
    this.idempotencyKey = idempotencyKey
  }
}

/** One way a response differs from its schema: where, and how. */
export type ContractIssue = {
  /** The path into the body, dotted (`items.2.price`); `""` is the body. */
  path: string
  message: string
}

/**
 * A success whose body the contract doesn't describe: the server and this
 * Client disagree. Unknown keys are not an issue (they are dropped), so an
 * older Client keeps working against a newer server.
 */
export class ContractError extends Error {
  /** The operation, as the contract names it (`GET /things/{id}`). */
  readonly operation: string
  readonly issues: ContractIssue[]

  constructor(operation: string, issues: ContractIssue[]) {
    const where = issues
      .map((issue) => `${issue.path || "(body)"}: ${issue.message}`)
      .join("; ")
    super(`${operation} answered a body the contract doesn't describe: ${where}`)
    this.name = "ContractError"
    this.operation = operation
    this.issues = issues
  }
}

/**
 * What a call checks its response with: a zod schema, read by its
 * `safeParse` alone.
 */
export type ResponseSchema = {
  safeParse(data: unknown):
    | { success: true; data: unknown }
    | {
        success: false
        error: {
          issues: ReadonlyArray<{
            path: ReadonlyArray<PropertyKey>
            message: string
          }>
        }
      }
}

/** How the client reaches the API, set once with `configure`. */
export type ClientConfig = {
  /** Prefixed to every path: the API's origin, or "" for the same origin. */
  baseUrl: string
  /** The session's bearer token, read for every operation that needs one. */
  token: () => string | null | undefined
  /**
   * The API rejected `token` (a `401` to an operation that sent it): the
   * session it belongs to is over, unless the call said `keepSession`.
   */
  onUnauthorized: (token: string) => void
}

const config: ClientConfig = {
  baseUrl: "",
  token: () => null,
  onUnauthorized: () => {},
}

/** Sets how the client reaches the API; unset fields keep their value. */
export function configure(settings: Partial<ClientConfig>) {
  Object.assign(config, settings)
}

/**
 * For <img src> and full-page navigations (a Browser route's URL builder):
 * the path, with its query, on the API's origin.
 */
export function apiUrl(path: string, query?: Call["query"]) {
  return buildUrl(path, query)
}

/** Per-call options every operation takes last. */
export type RequestOptions = {
  signal?: AbortSignal
  /** Extra headers, sent as they are. */
  headers?: Record<string, string>
  /**
   * A `401` here is an answer (a wrong code or password), not an expired
   * session: `onUnauthorized` is not called.
   */
  keepSession?: boolean
}

type QueryValue = string | number | boolean | null | undefined
type HeaderValue = string | number | boolean | null | undefined

/** One call, as the generated operations describe it. */
export type Call = {
  /** The operation, as the contract names it (`GET /things/{id}`). */
  operation: string
  method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
  path: string
  query?: { [name: string]: QueryValue }
  /** The operation's header parameters; `undefined` ones are not sent. */
  headers?: { [name: string]: HeaderValue }
  json?: unknown
  blob?: Blob
  /** Whether the operation carries the bearer auth marker. */
  secured: boolean
  /** What its success answers. */
  response: "json" | "blob" | "none"
  /** The schema a JSON success's body is checked with. */
  schema?: ResponseSchema
}

function buildUrl(path: string, query?: Call["query"]) {
  const params = new URLSearchParams()
  for (const [key, value] of Object.entries(query ?? {})) {
    if (value !== undefined && value !== null && value !== "")
      params.set(key, String(value))
  }
  const qs = params.toString()
  return `${config.baseUrl}${path}${qs ? `?${qs}` : ""}`
}

/**
 * A header parameter's value as sent. `If-Match` and `If-None-Match` hold
 * entity tags, so a bare version (`3`) is quoted (`"3"`); an `ETag` as
 * the API answered it, or `*`, is sent as it is.
 */
function headerValue(name: string, value: string | number | boolean) {
  const text = String(value)
  const tag = /^if-(none-)?match$/i.test(name)
  return tag && text !== "*" && !/^(W\/)?"/.test(text) ? `"${text}"` : text
}

/**
 * A fresh `Idempotency-Key`: a random (version 4) UUID. A call whose
 * operation takes one sends a fresh key when its caller gives none; make
 * one up front to send the same key with every try of one request.
 */
export function idempotencyKey(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16))
  // The version (4) and variant (RFC 9562) bits.
  const hex = Array.from(bytes, (byte, at) =>
    (at === 6 ? (byte & 0x0f) | 0x40 : at === 8 ? (byte & 0x3f) | 0x80 : byte)
      .toString(16)
      .padStart(2, "0")
  ).join("")
  return [
    hex.slice(0, 8),
    hex.slice(8, 12),
    hex.slice(12, 16),
    hex.slice(16, 20),
    hex.slice(20),
  ].join("-")
}

const keysOfVariables = new WeakMap<object, string>()

/**
 * The `Idempotency-Key` of a mutation's `variables`, fresh for each new
 * object. TanStack Query retries a mutation with the same variables, so
 * every retry of one `mutate` sends one key.
 */
export function idempotencyKeyOf(variables: object): string {
  let key = keysOfVariables.get(variables)
  if (key === undefined) {
    key = idempotencyKey()
    keysOfVariables.set(variables, key)
  }
  return key
}

/**
 * Used only when the server sent no message of its own (for instance a proxy
 * rejecting an oversized body before it reaches the API). The server's
 * `error.message` always wins.
 */
const FALLBACK_MESSAGES: Record<number, string> = {
  413: "The file is too large.",
  415: "That file type is not supported.",
}

async function toApiError(res: Response, idempotencyKey?: string) {
  let payload: unknown = null
  try {
    payload = await res.json()
  } catch {
    // empty or non-JSON body
  }
  const err = (
    payload as {
      error?: { code?: string; message?: string; details?: FieldDetails }
    } | null
  )?.error
  return new ApiError(
    res.status,
    err?.code ?? "unknown",
    err?.message ??
      FALLBACK_MESSAGES[res.status] ??
      (res.statusText || "Request failed"),
    err?.details ?? undefined,
    idempotencyKey
  )
}

/**
 * Sends `call`; resolves to its success's body, checked with its schema
 * (unknown keys dropped). Rejects with an ApiError, or a ContractError when
 * the body is not what the contract describes.
 */
export async function request<T>(
  call: Call,
  options: RequestOptions = {}
): Promise<T> {
  const headers: Record<string, string> = {
    Accept: call.response === "json" ? "application/json" : "*/*",
  }
  const token = call.secured ? config.token() : null
  if (token) headers.Authorization = `Bearer ${token}`
  if (call.blob) {
    headers["Content-Type"] = call.blob.type || "application/octet-stream"
  } else if (call.json !== undefined) {
    headers["Content-Type"] = "application/json"
  }
  for (const [name, value] of Object.entries(call.headers ?? {})) {
    if (value !== undefined && value !== null)
      headers[name] = headerValue(name, value)
  }
  if (options.headers) Object.assign(headers, options.headers)
  // A failure carries the key it sent, for a retry to send again.
  const sentKey = Object.entries(headers).find(
    ([name]) => name.toLowerCase() === "idempotency-key"
  )?.[1]

  let res: Response
  try {
    res = await fetch(buildUrl(call.path, call.query), {
      method: call.method,
      headers,
      body:
        call.blob ??
        (call.json !== undefined ? JSON.stringify(call.json) : undefined),
      signal: options.signal,
    })
  } catch (err) {
    if (err instanceof DOMException && err.name === "AbortError") throw err
    throw new ApiError(
      0,
      "network_error",
      "Cannot reach the server",
      undefined,
      sentKey
    )
  }

  if (!res.ok) {
    const error = await toApiError(res, sentKey)
    // Only a 401 for the token this call sent says the session is over; a
    // call sent without one says nothing about it.
    if (res.status === 401 && token && !options.keepSession)
      config.onUnauthorized(token)
    throw error
  }
  if (call.response === "blob") return (await res.blob()) as T
  if (call.response === "none" || res.status === 204) return undefined as T
  let body: unknown
  try {
    body = await res.json()
  } catch {
    // empty or non-JSON success body
    return null as T
  }
  if (!call.schema) return body as T
  const checked = call.schema.safeParse(body)
  if (!checked.success) {
    throw new ContractError(
      call.operation,
      checked.error.issues.map((issue) => ({
        path: issue.path.map(String).join("."),
        message: issue.message,
      }))
    )
  }
  return checked.data as T
}

/**
 * The page after `page`, for `useInfiniteQuery`'s `getNextPageParam`, or
 * `undefined` on the last page. A list answers one of two shapes: page
 * numbers (`page`, `per_page`, `total`), whose next page is `page + 1`
 * while rows remain, or cursors, whose next page starts at `next`.
 */
export function nextPage(page: {
  page: number
  per_page: number
  total: number
}): number | undefined
export function nextPage(page: { next?: string | null }): string | undefined
export function nextPage(
  page:
    | { page: number; per_page: number; total: number }
    | { next?: string | null }
): number | string | undefined {
  if ("total" in page)
    return page.page * page.per_page < page.total ? page.page + 1 : undefined
  return page.next ?? undefined
}
