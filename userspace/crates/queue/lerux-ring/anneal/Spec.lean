module
prelude
public import Trusted.MirSemantics

@[expose] public section

namespace Spec

open Trusted.MirAst Trusted.MirSemantics

/-!
Counter laws for the plain `word16`, `word32`, and `word64` functions.

`index` divides. Anneal's symbolic executor has no remainder form, and a safe
function's safety precondition does not exclude the zero-capacity panic, so
this specification does not claim that body. The receipt names those three
bodies as required and unverified.
-/

/-- `2` to the power of this integer width, in bits. -/
noncomputable def modulus (w : IntWidth) : Nat :=
  Nat.pow 2 w.bitWidth

/-- Unsigned scalar whose payload is `bits`. -/
def scalar (w : IntWidth) (bits : BitVec 128) : Val :=
  .scalar ⟨w, false, bits⟩

/-- `bits` fits in `w` as an unsigned value. -/
noncomputable def inRange (w : IntWidth) (bits : BitVec 128) : Prop :=
  bits.toNat < modulus w

/-- Wrapping distance from `head` up to `tail`, modulo `modulus w`.

`modulus w + tail - head` does not saturate when `head < modulus w`: the
minuend is at least the modulus. See [`distExact`].
-/
noncomputable def wrappingDist (w : IntWidth) (tail head : Nat) : Nat :=
  (modulus w + tail - head) % modulus w

/-- Next counter, wrapping at `modulus w`. -/
noncomputable def advanceNat (w : IntWidth) (cursor : Nat) : Nat :=
  (cursor + 1) % modulus w

/-- Normal return of an unsigned scalar whose value is `n`. -/
def retScalar (w : IntWidth) (n : Nat) : TerminalOut :=
  .returned ⟨scalar w (BitVec.ofNat 128 n), ⟨[]⟩⟩

/-- Normal return of a boolean. -/
def retBool (b : Bool) : TerminalOut :=
  .returned ⟨.bool b, ⟨[]⟩⟩

/-- Which counter law a captured path names. -/
inductive Op where
  | len
  | empty
  | full
  | advance
  | advanceTail
  | advanceHead

/-- `rust-path-v1::word{16,32,64}::{len,is_empty,is_full,advance,advance_tail,advance_head}`. -/
def parse (identity : String) : Option (IntWidth × Op) :=
  if identity = "rust-path-v1::word16::len" then some (.i16, .len)
  else if identity = "rust-path-v1::word16::is_empty" then some (.i16, .empty)
  else if identity = "rust-path-v1::word16::is_full" then some (.i16, .full)
  else if identity = "rust-path-v1::word16::advance" then some (.i16, .advance)
  else if identity = "rust-path-v1::word16::advance_tail" then some (.i16, .advanceTail)
  else if identity = "rust-path-v1::word16::advance_head" then some (.i16, .advanceHead)
  else if identity = "rust-path-v1::word32::len" then some (.i32, .len)
  else if identity = "rust-path-v1::word32::is_empty" then some (.i32, .empty)
  else if identity = "rust-path-v1::word32::is_full" then some (.i32, .full)
  else if identity = "rust-path-v1::word32::advance" then some (.i32, .advance)
  else if identity = "rust-path-v1::word32::advance_tail" then some (.i32, .advanceTail)
  else if identity = "rust-path-v1::word32::advance_head" then some (.i32, .advanceHead)
  else if identity = "rust-path-v1::word64::len" then some (.i64, .len)
  else if identity = "rust-path-v1::word64::is_empty" then some (.i64, .empty)
  else if identity = "rust-path-v1::word64::is_full" then some (.i64, .full)
  else if identity = "rust-path-v1::word64::advance" then some (.i64, .advance)
  else if identity = "rust-path-v1::word64::advance_tail" then some (.i64, .advanceTail)
  else if identity = "rust-path-v1::word64::advance_head" then some (.i64, .advanceHead)
  else none

theorem modulus_pos (w : IntWidth) : 0 < modulus w := by
  cases w <;> (unfold modulus; decide)

/-- The subtraction in [`wrappingDist`] does not saturate. -/
theorem distExact (w : IntWidth) (tail head : Nat) (hh : head < modulus w) :
    modulus w + tail - head + head = modulus w + tail := by
  apply Nat.sub_add_cancel
  exact Nat.le_trans (Nat.le_of_lt hh) (Nat.le_add_right (modulus w) tail)

theorem zero_inRange (w : IntWidth) : inRange w (BitVec.ofNat 128 0) := by
  cases w <;> (unfold inRange modulus; decide)

noncomputable def lenLaw (p : Program) (defId : Nat) (body : Body) (w : IntWidth) : Prop :=
  ∀ tail head : BitVec 128,
    inRange w tail → inRange w head →
      ValidEntryArgs body [scalar w tail, scalar w head] →
        WellFormed (entryProgForBody p defId)
            { args := [scalar w tail, scalar w head] } ∧
          Behavior (entryProgForBody p defId)
              { args := [scalar w tail, scalar w head] }
              (retScalar w (wrappingDist w tail.toNat head.toNat)) ∧
          ¬Diverges (entryProgForBody p defId)
            { args := [scalar w tail, scalar w head] }

noncomputable def emptyLaw (p : Program) (defId : Nat) (body : Body) (w : IntWidth) : Prop :=
  ∀ tail head : BitVec 128,
    inRange w tail → inRange w head →
      ValidEntryArgs body [scalar w tail, scalar w head] →
        (wrappingDist w tail.toNat head.toNat = 0 ↔ tail.toNat = head.toNat) ∧
          WellFormed (entryProgForBody p defId)
              { args := [scalar w tail, scalar w head] } ∧
            Behavior (entryProgForBody p defId)
                { args := [scalar w tail, scalar w head] }
                (retBool (Nat.beq tail.toNat head.toNat)) ∧
            ¬Diverges (entryProgForBody p defId)
              { args := [scalar w tail, scalar w head] }

noncomputable def fullLaw (p : Program) (defId : Nat) (body : Body) (w : IntWidth) : Prop :=
  ∀ tail head cap : BitVec 128,
    inRange w tail → inRange w head → inRange w cap →
      ValidEntryArgs body [scalar w tail, scalar w head, scalar w cap] →
        WellFormed (entryProgForBody p defId)
            { args := [scalar w tail, scalar w head, scalar w cap] } ∧
          Behavior (entryProgForBody p defId)
              { args := [scalar w tail, scalar w head, scalar w cap] }
              (retBool (Nat.beq (wrappingDist w tail.toNat head.toNat) cap.toNat)) ∧
          ¬Diverges (entryProgForBody p defId)
            { args := [scalar w tail, scalar w head, scalar w cap] }

noncomputable def advanceLaw (p : Program) (defId : Nat) (body : Body) (w : IntWidth) : Prop :=
  ∀ cursor : BitVec 128,
    inRange w cursor →
      ValidEntryArgs body [scalar w cursor] →
        WellFormed (entryProgForBody p defId) { args := [scalar w cursor] } ∧
          Behavior (entryProgForBody p defId) { args := [scalar w cursor] }
            (retScalar w (advanceNat w cursor.toNat)) ∧
          ¬Diverges (entryProgForBody p defId) { args := [scalar w cursor] }

noncomputable def advanceTailLaw (p : Program) (defId : Nat) (body : Body) (w : IntWidth) : Prop :=
  ∀ tail head cap : BitVec 128,
    inRange w tail → inRange w head → inRange w cap →
      ValidEntryArgs body [scalar w tail, scalar w head, scalar w cap] →
        WellFormed (entryProgForBody p defId)
            { args := [scalar w tail, scalar w head, scalar w cap] } ∧
          Behavior (entryProgForBody p defId)
              { args := [scalar w tail, scalar w head, scalar w cap] }
              (retScalar w (advanceNat w tail.toNat)) ∧
          ¬Diverges (entryProgForBody p defId)
            { args := [scalar w tail, scalar w head, scalar w cap] } ∧
          (cap.toNat ≠ 0 →
            wrappingDist w tail.toNat head.toNat < cap.toNat →
              wrappingDist w (advanceNat w tail.toNat) head.toNat =
                wrappingDist w tail.toNat head.toNat + 1)

noncomputable def advanceHeadLaw (p : Program) (defId : Nat) (body : Body) (w : IntWidth) : Prop :=
  ∀ head tail : BitVec 128,
    inRange w head → inRange w tail →
      ValidEntryArgs body [scalar w head, scalar w tail] →
        WellFormed (entryProgForBody p defId)
            { args := [scalar w head, scalar w tail] } ∧
          Behavior (entryProgForBody p defId)
              { args := [scalar w head, scalar w tail] }
              (retScalar w (advanceNat w head.toNat)) ∧
          ¬Diverges (entryProgForBody p defId)
            { args := [scalar w head, scalar w tail] } ∧
          (wrappingDist w tail.toNat head.toNat ≠ 0 →
            wrappingDist w tail.toNat (advanceNat w head.toNat) + 1 =
              wrappingDist w tail.toNat head.toNat)

noncomputable def law (p : Program) (defId : Nat) (body : Body) (w : IntWidth) (op : Op) : Prop :=
  match op with
  | .len => lenLaw p defId body w
  | .empty => emptyLaw p defId body w
  | .full => fullLaw p defId body w
  | .advance => advanceLaw p defId body w
  | .advanceTail => advanceTailLaw p defId body w
  | .advanceHead => advanceHeadLaw p defId body w

/-- Every captured body is one of the six counter operations, and it meets that law. -/
noncomputable def holds (p : Program) : Prop :=
  ∀ defId : Nat, ∀ body : Body,
    Trusted.MirSemantics.getElem? p.bodies defId = some body →
      match parse body.identity with
      | some (w, op) => law p defId body w op
      | none => False

noncomputable def specs : Specs := ⟨fun _ _ => True, holds⟩

end Spec

end
