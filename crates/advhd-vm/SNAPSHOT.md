# Rust VM snapshot schema 1

This is a runtime-owned persistence format, not the original engine's save
format. `VmSnapshot::capture_with_program_ids(vm, identify)` captures state;
`restore(resolve_id)` rebuilds references using the host's canonical script
arenas. The convenience `capture(vm)` uses existing nonempty origins as IDs.
Programs without origins require explicit IDs. Different allocations cannot
claim one ID. IDs may distinguish root/call/callback/system copies of one script.
The original `Option<String>` origin is recorded separately and must match at
restore; assigning an origin to an originally originless call changes semantics.

Use bincode 1 with the host's fixed options for persistence. Binary f32/f64
encoding retains NaN payloads, signed zero and infinities; JSON does not satisfy
this contract. The host owns file bounds, checksum, script/resource fingerprints,
atomic replacement and validation before mutating the running session. The VM
schema version is checked before any resolver call. Origin matching cannot prove
that two same-named script bodies are identical: resource fingerprint validation
is mandatory in the host.

## VM fields covered

The capture implementation exhaustively destructures `NativeScriptVm` so adding
a field requires an explicit persistence decision at compile time.

- `control`: program ID, PC, all flags and all numeric float bits.
- `frames`, `max_depth`: ordered program-ID/return-PC pairs and configured limit.
- `pending_text`, `callback_text_waits`, `callback_batch`, `callback_frames`:
  current input, historical input FIFO and callback dispatch/frame state.
- `next_text_id`, `next_input_order`, `text_input_order`: input identity and order.
- `speaker_name`, `face_name`, `read_choices`: exact cached strings and read sets.
- `scene_shake`: stage/kind/amplitude/duration/first-tick/elapsed/repeats and flags.
- `pna_session`: waits, events, callbacks, target UTF-16, ready flags, input
  eligibility/order/tokens, next registration and capability flag.
- `named_strings`: complete UTF-16 map and dirty flag.
- `animations`: waiting and same-batch waits, completion FIFO, input registration
  FIFO and generation. Actual visual tracks reside in the host scene below.
- `timers`: bank list order/hash/bucket count and each clock, waiting/event FIFOs,
  capability flag and next input token.
- `transition`: driver clock including delay/first-tick/style/phase, completion
  emission, waiting/active/async flags and queued-completion count.
- `shortcuts`: gesture restriction, data restriction and retained backup toggle.
- `parallel`: registered program, schedule phase/ranges/child PC/skip override,
  pending dispatch flags, child-PC program provenance, suspended root PC/call
  frames/callback depths/timer FIFO/text request.
- `pending_window`, `next_window_id`: raw request, operation, callback and batch
  flags, phase, continuation PC and next identity.
- `pending_capture`, `next_capture_id`: request, continuation PC and next identity.

Active/return/pending-operation PCs and parallel range/cursor PCs must be decoded
instruction starts or the exact terminal body boundary already accepted by the
VM. Operand interiors and out-of-body PCs are rejected. Callback depths must be
strictly nested and refer to existing frames. Historical `TextWait.from` and
`next_pc` are retained as provenance, not execution cursors: queued registrations
can outlive their source callback, and the existing runtime does not retain that
source's identity. No guessed program mapping is applied to these diagnostic PCs.

## Host state supported by serde

The host must persist its state at the same boundary as the VM. Serde covers the
following owned VM-library types without resetting their internals:

- `SceneState`, all layer/event order and payloads, camera vectors/tracks, dirty
  flag; `StandardGraphic`, identities, kinds, effects, enabled/options/association,
  transforms/colors/rectangles, main/secondary payload and mask offset.
- Full PNA key lists, unique frames and playback clocks/key index; position
  channel segments, active scalar clock, replay counts, looping progress,
  accumulated float values, queued segments and finish requests.
- `TextState`, current submission/markup/X spans, read bitsets, pending history,
  previous history and all archived metadata/opaque checkpoints.
  `map_checkpoints` transforms only the host checkpoint value and retains all
  other fields; callers must explicitly reject unsupported recursive checkpoints.
- `NamedEffects`, noise state, rain config/particles/grounding, and the complete
  MT19937 random stream (624 words plus cursor).
- Sound-pan reference/slot/table and scene-shake frame data.

Payloads and device resources remain host responsibilities. Neither this API nor
serde captures OS handles, renderer images, audio output position, input queues
or the host's other RNG streams implicitly. No snapshot operation runs script
instructions or assumes that live animation has completed.

## Regression evidence

Tests serialize through bincode and reconstruct fresh state, then compare exact
serialized state and subsequent behavior for call/return + timers + special
float bits; active scene animation + completion/input queues; an in-flight
parallel child and suspended root; MT19937 across multiple twists and rain
updates; pending window/capture/PNA/text registrations; and checkpoint mapping.
Negative tests reject unresolved/mismatched programs, duplicate IDs, schema
versions, operand-interior active/return/pending-operation PCs.
