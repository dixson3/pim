// Compile-only check of the result types in index.d.ts (issue #11). Every
// function here is type-checked by `npm run test:types` and never executed:
// each call reads a required field without a cast, and a `@ts-expect-error`
// read of a field the type does not have proves the call is not `any`.
//
// Author: James Dixson (dixson3). License: MIT.
import type { ErrorDetailsContract, ErrorDetailsLockWait, Pim, PimStore, ReadSession } from '../../index'
import { Pim as PimClass, graphExport, status } from '../../index'

export function nodes(p: Pim): string[] {
  const made = p.nodeCreate({ kind: 'task' })
  // @ts-expect-error a node result has no `nodes`
  made.nodes
  const shown = p.nodeShow({ id: made.node.id })
  const updated = p.nodeUpdate({ id: made.node.id, 'set-str': ['a=b'] })
  const closed = p.nodeClose({ id: made.node.id })
  const reopened = p.nodeReopen({ id: made.node.id })
  const removed = p.nodeRm({ id: made.node.id, yes: true })
  const app: string | null = shown.app
  const listed = p.nodeList()
  const count: number = listed.count
  // @ts-expect-error a list has no `node`
  listed.node
  return [made.node.effective_status, updated.node.kind, closed.node.status, reopened.ns, removed.store, String(app), String(count), listed.nodes[0].effective_status]
}

export function plainNodes(p: Pim): string[] {
  const labelled = p.labelAdd({ id: 'x', label: 'l' })
  // @ts-expect-error label results carry the plain node, without effective_status
  labelled.node.effective_status
  const unlabelled = p.labelRm({ id: 'x', label: 'l' })
  const commented = p.comment({ id: 'x', text: 't' })
  return [labelled.node.status, unlabelled.node.id, commented.node.comments?.[0]?.body ?? '']
}

export function edges(p: Pim): string[] {
  const added = p.edgeAdd({ from: 'a', to: 'b', type: 't' })
  const removed = p.edgeRm({ from: 'a', edge: added.edge.id })
  const listed = p.edgeList({ id: 'a' })
  // @ts-expect-error an edge view has no `labels`
  added.edge.labels
  const direction: 'incoming' | 'outgoing' = listed.direction
  return [added.edge.to_node?.title ?? '', removed.removed, removed.from, direction, listed.edges[0].type]
}

export function refs(p: Pim): string[] {
  const added = p.refAdd({ node: 'a', kind: 'url', target: 'https://example.org' })
  const listed = p.refList({ node: 'a' })
  const removed = p.refRm({ node: 'a', reference: 'r' })
  // @ts-expect-error a ref result has no `store`
  listed.store
  return [added.backend, added.added?.id ?? '', listed.refs[0].target, removed.removed ?? '']
}

export function handle(p: Pim): Array<string | number> {
  const receipt = p.lastCommand()
  const error = p.lastError()
  const identity = p.storeIdentity()
  // @ts-expect-error the receipt may be null
  receipt.command_id
  // @ts-expect-error the Node error names its exit code `exitCode`
  error?.exit_code
  const head = typeof identity.head === 'string' ? identity.head : identity.head?.id ?? ''
  return [receipt?.head.sequence ?? 0, error?.exitCode ?? 0, error?.code ?? '', identity.backend, head]
}

export function errorDetails(p: Pim): string {
  const details = p.lastError()?.details ?? {}
  if (!('contract_code' in details)) return ''
  // @ts-expect-error checking the discriminator key does not narrow the open map
  const uncast: ErrorDetailsContract = details
  const contract = details as ErrorDetailsContract
  return contract.contract_code + String(uncast)
}

export function readiness(p: Pim, s: ReadSession): Array<string | number> {
  const ready = p.builtin('readiness', { explain: true })
  // @ts-expect-error the `readiness` overload is selected, so a missing field is an error
  ready.nodes
  const other = p.builtin('gate.show', { gate: 'g' })
  const anything: unknown = other.not_typed_here // any for every other id
  const session = s.readiness()
  // @ts-expect-error readiness has no `store`
  session.store
  return [ready.app, ready.ready.length, session.ns, String(anything)]
}

export function verbs(p: Pim): string[] {
  const made = p.verb('node_create', { kind: 'task' })
  const labelled = p.verb('label_add', { id: made.node.id, label: 'l' })
  // @ts-expect-error the `label_add` overload returns the plain node
  labelled.node.effective_status
  // @ts-expect-error the `node_create` overload is selected
  made.nodes
  const untyped = p.verb('app_show', { app: 'issue' })
  return [made.node.effective_status, labelled.node.kind, String(untyped.anything)]
}

export function session(s: ReadSession): string[] {
  const shown = s.nodeShow({ id: 'a' })
  const listed = s.nodeList()
  const refs = s.refList({ node: 'a' })
  const ref = s.refShow({ node: 'a', reference: 'r' })
  // @ts-expect-error a ref record has no `refs`
  ref.refs
  return [shown.node.effective_status, String(listed.count), refs.backend, ref.target]
}

export function store(st: PimStore): Array<string | number> {
  const report = st.apply([])
  const node = st.get('a')
  const found = st.query({})
  // @ts-expect-error get may return null
  node.id
  // @ts-expect-error the low-level store returns the plain node
  found[0].effective_status
  return [report.iotas, report.created[0], node?.kind ?? '', found.length]
}

export function storeless(): Array<string | number> {
  const s = status()
  // @ts-expect-error status has no `store`
  s.store
  return [s.version, s.schema_version]
}

export function openMaps(p: Pim): number[] {
  const made = p.nodeCreate({ kind: 'task' })
  // @ts-expect-error `labels` is omitted when empty, so it may be undefined
  made.node.labels.length
  const props = made.node.props ?? {}
  // @ts-expect-error an open map's values are unknown until narrowed
  props.title.length
  const title = props.title
  return [typeof title === 'string' ? title.length : 0]
}

export function lockWait(p: Pim): number[] {
  const bounded = PimClass.open('edn:s.edn', 'work', { lockTimeoutMs: 200 })
  const made = p.verb('node_create', { kind: 'task' }, { lockTimeoutMs: 200 })
  // @ts-expect-error the typed overload still applies with per-call options
  made.nodes
  const ready = p.builtin('readiness', {}, { lockTimeoutMs: 0 })
  p.run('create', { title: 't' }, undefined, { lockTimeoutMs: 200 })
  const session = p.readSession({ lockTimeoutMs: 200 })
  // @ts-expect-error the per-call options have one key
  p.verb('node_list', {}, { lockTimeout: 5 })
  graphExport('file:out.edn', { store: 'edn:s.edn', 'lock-timeout-ms': 200 })
  const details = p.lastError()?.details ?? {}
  // A closed variant: check the discriminator key, then cast through `unknown`.
  const wait = 'waited_ms' in details ? (details as unknown as ErrorDetailsLockWait) : null
  return [wait?.waited_ms ?? 0, wait?.lock_timeout_ms ?? 0, ready.ready.length, session.cursor.seq, bounded.storeUri.length]
}
