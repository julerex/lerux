module
prelude
public import Expected
import Anneal.MirSymExecCall
import Anneal.MirWp.Reflection
import Anneal.MirWp.Scalars
import Anneal.MirTotal.Ops
import Anneal.AiPcc.BitArith
import Anneal.AiPcc.MirBridge

set_option maxHeartbeats 8000000

namespace Proof

open Trusted.MirAst Trusted.MirSemantics
open Anneal.MirSymExec Anneal.MirSymExecCall
open Anneal.MirWp Anneal.MirTotal Anneal.AiPcc

def v (i : Nat) (w : IntWidth) : SymVal :=
  .scalar (.var i w false)

def one (w : IntWidth) : SymScalar :=
  .lit ⟨w, false, BitVec.ofNat 128 1⟩

def env1 (a : Val) : SymEnv
  | 0 => a
  | _ => .unit

def env2 (a b : Val) : SymEnv
  | 0 => a
  | 1 => b
  | _ => .unit

def env3 (a b c : Val) : SymEnv
  | 0 => a
  | 1 => b
  | 2 => c
  | _ => .unit

theorem condsNil (env : SymEnv) : condsHold env [] = true := rfl

theorem modulus_eq (w : IntWidth) : intWidthModulus w = Spec.modulus w := by
  cases w <;> decide

theorem modPow_eq (w : IntWidth) :
    modPow2 (bitWidthComp w) = Spec.modulus w := by
  cases w <;> decide

theorem toNat_lt_of_trunc {w : IntWidth} {b : BitVec 128}
    (h : truncateBits w b = b) : b.toNat < Spec.modulus w := by
  have hmod := toNat_truncateBits w b
  rw [h] at hmod
  have hm := modulus_eq w
  rw [hm] at hmod
  have hpos := Spec.modulus_pos w
  have hlt : b.toNat % Spec.modulus w < Spec.modulus w := Nat.mod_lt _ hpos
  rw [hmod]
  exact hlt

theorem match1 {w : IntWidth} (a : BitVec 128)
    (ha : checkVal (Spec.scalar w a) (.int w false) = true) :
    checkArgsMatch [Spec.scalar w a] [.int w false] = true := by
  unfold checkArgsMatch
  rw [ha]
  unfold checkArgsMatch
  rfl

theorem match2 {w : IntWidth} (a b : BitVec 128)
    (ha : checkVal (Spec.scalar w a) (.int w false) = true)
    (hb : checkVal (Spec.scalar w b) (.int w false) = true) :
    checkArgsMatch [Spec.scalar w a, Spec.scalar w b]
      [.int w false, .int w false] = true := by
  unfold checkArgsMatch
  rw [ha]
  unfold checkArgsMatch
  rw [hb]
  unfold checkArgsMatch
  rfl

theorem match3 {w : IntWidth} (a b c : BitVec 128)
    (ha : checkVal (Spec.scalar w a) (.int w false) = true)
    (hb : checkVal (Spec.scalar w b) (.int w false) = true)
    (hc : checkVal (Spec.scalar w c) (.int w false) = true) :
    checkArgsMatch [Spec.scalar w a, Spec.scalar w b, Spec.scalar w c]
      [.int w false, .int w false, .int w false] = true := by
  unfold checkArgsMatch
  rw [ha]
  unfold checkArgsMatch
  rw [hb]
  unfold checkArgsMatch
  rw [hc]
  unfold checkArgsMatch
  rfl

theorem var_eval {w : IntWidth} {id : Nat} {b : BitVec 128} {env : SymEnv}
    (hEnv : env id = Spec.scalar w b)
    (hVal : checkVal (Spec.scalar w b) (.int w false) = true) :
    (SymScalar.var id w false).eval env = ⟨w, false, b⟩ := by
  have h := symScalar_var_eval (env := env) (id := id) (w := w) (s := false)
    (by rw [hEnv]; exact hVal)
  rw [hEnv] at h
  injection h with hSv

theorem one_eval (w : IntWidth) (env : SymEnv)
    (hw : w = .i16 ∨ w = .i32 ∨ w = .i64) :
    (one w).eval env = ⟨w, false, BitVec.ofNat 128 1⟩ := by
  apply symScalar_lit_eval
  cases hw with
  | inl h =>
    subst h
    unfold SymScalar.wf
    decide
  | inr hw =>
    cases hw with
    | inl h =>
      subst h
      unfold SymScalar.wf
      decide
    | inr h =>
      subst h
      unfold SymScalar.wf
      decide

theorem sub_eval (w : IntWidth) (tail head : BitVec 128) (env : SymEnv)
    (ht : tail.toNat < Spec.modulus w) (hh : head.toNat < Spec.modulus w)
    (h0 : env 0 = Spec.scalar w tail) (h1 : env 1 = Spec.scalar w head)
    (hv0 : checkVal (Spec.scalar w tail) (.int w false) = true)
    (hv1 : checkVal (Spec.scalar w head) (.int w false) = true) :
    (SymScalar.binOp .sub (.var 0 w false) (.var 1 w false)).eval env =
      ⟨w, false, BitVec.ofNat 128 (Spec.wrappingDist w tail.toNat head.toNat)⟩ := by
  have ht' : tail.toNat < modPow2 (bitWidthComp w) := by rw [modPow_eq]; exact ht
  have hh' : head.toNat < modPow2 (bitWidthComp w) := by rw [modPow_eq]; exact hh
  have hL := var_eval (id := 0) h0 hv0
  have hR := var_eval (id := 1) h1 hv1
  have hEval :
      (SymScalar.binOp .sub (.var 0 w false) (.var 1 w false)).eval env =
        (match evalBinOpComp .sub
            (.scalar ((SymScalar.var 0 w false).eval env))
            (.scalar ((SymScalar.var 1 w false).eval env)) with
          | .ok (.scalar sv) => sv
          | _ => ⟨w, false, BitVec.ofNat 128 0⟩) := by
    rfl
  rw [hEval, hL, hR, evalBinOpComp_eq, evalBinOp_uint_sub ht' hh']
  unfold wrapVal Spec.wrappingDist
  rw [modPow_eq]
  rfl

theorem one_lt (w : IntWidth) (hw : w = .i16 ∨ w = .i32 ∨ w = .i64) :
    (BitVec.ofNat 128 1).toNat < modPow2 (bitWidthComp w) := by
  cases hw with
  | inl h =>
    subst h
    rw [modPow_eq]
    decide
  | inr hw =>
    cases hw with
    | inl h =>
      subst h
      rw [modPow_eq]
      decide
    | inr h =>
      subst h
      rw [modPow_eq]
      decide

theorem add1_eval (w : IntWidth) (cursor : BitVec 128) (env : SymEnv)
    (hc : cursor.toNat < Spec.modulus w)
    (h0 : env 0 = Spec.scalar w cursor)
    (hv : checkVal (Spec.scalar w cursor) (.int w false) = true)
    (hw : w = .i16 ∨ w = .i32 ∨ w = .i64) :
    (SymScalar.binOp .add (.var 0 w false) (one w)).eval env =
      ⟨w, false, BitVec.ofNat 128 (Spec.advanceNat w cursor.toNat)⟩ := by
  have hc' : cursor.toNat < modPow2 (bitWidthComp w) := by rw [modPow_eq]; exact hc
  have hL := var_eval (id := 0) h0 hv
  have hR := one_eval w env hw
  have hEval :
      (SymScalar.binOp .add (.var 0 w false) (one w)).eval env =
        (match evalBinOpComp .add
            (.scalar ((SymScalar.var 0 w false).eval env))
            (.scalar ((one w).eval env)) with
          | .ok (.scalar sv) => sv
          | _ => ⟨w, false, BitVec.ofNat 128 0⟩) := by
    rfl
  rw [hEval, hL, hR, evalBinOpComp_eq, evalBinOp_uint_add hc' (one_lt w hw)]
  unfold wrapVal Spec.advanceNat
  rw [modPow_eq]
  rfl

theorem eq_eval (w : IntWidth) (a b : BitVec 128) (env : SymEnv)
    (ha : a.toNat < Spec.modulus w) (hb : b.toNat < Spec.modulus w)
    (h0 : env 0 = Spec.scalar w a) (h1 : env 1 = Spec.scalar w b)
    (hv0 : checkVal (Spec.scalar w a) (.int w false) = true)
    (hv1 : checkVal (Spec.scalar w b) (.int w false) = true) :
    (SymBool.cmp .eq (.var 0 w false) (.var 1 w false)).eval env =
      Nat.beq a.toNat b.toNat := by
  have ha' : a.toNat < modPow2 (bitWidthComp w) := by rw [modPow_eq]; exact ha
  have hb' : b.toNat < modPow2 (bitWidthComp w) := by rw [modPow_eq]; exact hb
  have hL := var_eval (id := 0) h0 hv0
  have hR := var_eval (id := 1) h1 hv1
  have hEval :
      (SymBool.cmp .eq (.var 0 w false) (.var 1 w false)).eval env =
        (match evalBinOpComp .eq
            (.scalar ((SymScalar.var 0 w false).eval env))
            (.scalar ((SymScalar.var 1 w false).eval env)) with
          | .ok (.bool bit) => bit
          | _ => false) := by
    rfl
  rw [hEval, hL, hR, evalBinOpComp_eq, evalBinOp_uint_eq ha' hb']

theorem full_eval (w : IntWidth) (tail head cap : BitVec 128) (env : SymEnv)
    (ht : tail.toNat < Spec.modulus w) (hh : head.toNat < Spec.modulus w)
    (hc : cap.toNat < Spec.modulus w)
    (h0 : env 0 = Spec.scalar w tail) (h1 : env 1 = Spec.scalar w head)
    (h2 : env 2 = Spec.scalar w cap)
    (hv0 : checkVal (Spec.scalar w tail) (.int w false) = true)
    (hv1 : checkVal (Spec.scalar w head) (.int w false) = true)
    (hv2 : checkVal (Spec.scalar w cap) (.int w false) = true) :
    (SymBool.cmp .eq
        (.binOp .sub (.var 0 w false) (.var 1 w false))
        (.var 2 w false)).eval env =
      Nat.beq (Spec.wrappingDist w tail.toNat head.toNat) cap.toNat := by
  have hCap : cap.toNat < modPow2 (bitWidthComp w) := by rw [modPow_eq]; exact hc
  have hDistLt : Spec.wrappingDist w tail.toNat head.toNat < Nat.pow 2 128 := by
    have hmod : Spec.wrappingDist w tail.toNat head.toNat < Spec.modulus w :=
      Nat.mod_lt _ (Spec.modulus_pos w)
    have h128 : Spec.modulus w ≤ Nat.pow 2 128 := by
      cases w <;> (unfold Spec.modulus; decide)
    exact Nat.lt_of_lt_of_le hmod h128
  have hToNat :
      (BitVec.ofNat 128 (Spec.wrappingDist w tail.toNat head.toNat)).toNat =
        Spec.wrappingDist w tail.toNat head.toNat := by
    have hEq :
        (BitVec.ofNat 128 (Spec.wrappingDist w tail.toNat head.toNat)).toNat =
          Spec.wrappingDist w tail.toNat head.toNat % Nat.pow 2 128 := rfl
    rw [hEq, Nat.mod_eq_of_lt hDistLt]
  have hDist :
      (BitVec.ofNat 128 (Spec.wrappingDist w tail.toNat head.toNat)).toNat <
        modPow2 (bitWidthComp w) := by
    rw [hToNat, modPow_eq]
    exact Nat.mod_lt _ (Spec.modulus_pos w)
  have hL := sub_eval w tail head env ht hh h0 h1 hv0 hv1
  have hR := var_eval (id := 2) h2 hv2
  have hEval :
      (SymBool.cmp .eq
          (.binOp .sub (.var 0 w false) (.var 1 w false))
          (.var 2 w false)).eval env =
        (match evalBinOpComp .eq
            (.scalar ((SymScalar.binOp .sub (.var 0 w false) (.var 1 w false)).eval env))
            (.scalar ((SymScalar.var 2 w false).eval env)) with
          | .ok (.bool bit) => bit
          | _ => false) := by
    rfl
  rw [hEval, hL, hR, evalBinOpComp_eq, evalBinOp_uint_eq hDist hCap, hToNat]

theorem scalar_of_check (w : IntWidth) (v : Val)
    (hv : checkVal v (.int w false) = true) :
    ∃ bits : BitVec 128, v = Spec.scalar w bits ∧ Spec.inRange w bits := by
  have hex := (checkVal_int_iff (v := v) (w := w) (s := false)).1 hv
  cases hex with
  | intro bits rest =>
    cases rest with
    | intro hEq hTr =>
      exact ⟨bits, by unfold Spec.scalar; exact hEq, toNat_lt_of_trunc hTr⟩

theorem args1 (w : IntWidth) (args : List Val)
    (h : checkArgsMatch args [.int w false] = true) :
    ∃ bits : BitVec 128,
      args = [Spec.scalar w bits] ∧ Spec.inRange w bits := by
  have h1 := checkArgsMatch_cons_iff.mp h
  cases h1 with
  | intro v rest1 =>
    cases rest1 with
    | intro rest hpack =>
      cases hpack with
      | intro hEq hpack =>
        cases hpack with
        | intro hv hRest =>
          have hNil := checkArgsMatch_nil_iff.mp hRest
          subst hNil
          subst hEq
          have hS := scalar_of_check w v hv
          cases hS with
          | intro bits hpack =>
            cases hpack with
            | intro hV hR =>
              exact ⟨bits, by rw [hV], hR⟩

theorem args2 (w : IntWidth) (args : List Val)
    (h : checkArgsMatch args [.int w false, .int w false] = true) :
    ∃ a b : BitVec 128,
      args = [Spec.scalar w a, Spec.scalar w b] ∧
      Spec.inRange w a ∧ Spec.inRange w b := by
  have h1 := checkArgsMatch_cons_iff.mp h
  cases h1 with
  | intro v rest1 =>
    cases rest1 with
    | intro rest hpack =>
      cases hpack with
      | intro hEq hpack =>
        cases hpack with
        | intro hv hRest =>
          subst hEq
          have h2 := checkArgsMatch_cons_iff.mp hRest
          cases h2 with
          | intro v2 rest2 =>
            cases rest2 with
            | intro restB hpack =>
              cases hpack with
              | intro hEq2 hpack =>
                cases hpack with
                | intro hv2 hNil0 =>
                  have hNil := checkArgsMatch_nil_iff.mp hNil0
                  subst hNil
                  subst hEq2
                  have hA := scalar_of_check w v hv
                  cases hA with
                  | intro a hpack =>
                    cases hpack with
                    | intro hVa hRa =>
                      have hB := scalar_of_check w v2 hv2
                      cases hB with
                      | intro b hpack =>
                        cases hpack with
                        | intro hVb hRb =>
                          exact ⟨a, b, by rw [hVa, hVb], hRa, hRb⟩

theorem args3 (w : IntWidth) (args : List Val)
    (h : checkArgsMatch args [.int w false, .int w false, .int w false] = true) :
    ∃ a b c : BitVec 128,
      args = [Spec.scalar w a, Spec.scalar w b, Spec.scalar w c] ∧
      Spec.inRange w a ∧ Spec.inRange w b ∧ Spec.inRange w c := by
  have h1 := checkArgsMatch_cons_iff.mp h
  cases h1 with
  | intro v rest1 =>
    cases rest1 with
    | intro rest hpack =>
      cases hpack with
      | intro hEq hpack =>
        cases hpack with
        | intro hv hRest =>
          subst hEq
          have h2 := args2 w rest hRest
          cases h2 with
          | intro b rest2 =>
            cases rest2 with
            | intro c hpack =>
              cases hpack with
              | intro hEq2 hpack =>
                cases hpack with
                | intro hRb hRc =>
                  have hA := scalar_of_check w v hv
                  cases hA with
                  | intro a hpack =>
                    cases hpack with
                    | intro hVa hRa =>
                      exact ⟨a, b, c, by rw [hVa, hEq2], hRa, hRb, hRc⟩

/-- Equality of in-range counters is a zero wrapping distance. -/
theorem dist_zero_iff (w : IntWidth) (tail head : Nat)
    (ht : tail < Spec.modulus w) (hh : head < Spec.modulus w) :
    Spec.wrappingDist w tail head = 0 ↔ tail = head := by
  have hm : 0 < Spec.modulus w := Spec.modulus_pos w
  constructor
  case mp =>
    intro h0
    cases Nat.decLe head tail with
    | isTrue hge =>
      have hsplit : Spec.modulus w + tail - head =
          Spec.modulus w + (tail - head) := Nat.add_sub_assoc hge _
      have hsmall : tail - head < Spec.modulus w :=
        Nat.lt_of_le_of_lt (Nat.sub_le tail head) ht
      unfold Spec.wrappingDist at h0
      rw [hsplit, Nat.add_mod_left, Nat.mod_eq_of_lt hsmall] at h0
      have hsum : head + (tail - head) = tail := Nat.add_sub_of_le hge
      rw [h0, Nat.add_zero] at hsum
      exact hsum.symm
    | isFalse hnge =>
      have hlt : tail < head := Nat.lt_of_not_le hnge
      have hpos : 0 < head - tail := Nat.sub_pos_of_lt hlt
      have hltm : head - tail < Spec.modulus w :=
        Nat.lt_of_le_of_lt (Nat.sub_le head tail) hh
      have hform : Spec.modulus w + tail - head =
          Spec.modulus w - (head - tail) := by
        have hsub :
            Spec.modulus w + tail - head =
              Spec.modulus w + tail - (tail + (head - tail)) :=
          congrArg (fun x => Spec.modulus w + tail - x)
            (Nat.add_sub_of_le (Nat.le_of_lt hlt)).symm
        have hsplit :
            Spec.modulus w + tail - (tail + (head - tail)) =
              Spec.modulus w + tail - tail - (head - tail) := by
          rw [← Nat.sub_sub]
        have hcancel :
            Spec.modulus w + tail - tail - (head - tail) =
              Spec.modulus w - (head - tail) := by
          rw [Nat.add_sub_cancel]
        exact hsub.trans (hsplit.trans hcancel)
      have hsmall : Spec.modulus w - (head - tail) < Spec.modulus w :=
        Nat.sub_lt hm hpos
      unfold Spec.wrappingDist at h0
      rw [hform, Nat.mod_eq_of_lt hsmall] at h0
      exact absurd h0 (Nat.ne_of_gt (Nat.sub_pos_of_lt hltm))
  case mpr =>
    intro heq
    subst heq
    unfold Spec.wrappingDist
    rw [Nat.add_sub_cancel, Nat.mod_self]

/-- A not-full push increases the wrapping distance by one. -/
theorem dist_succ (w : IntWidth) (tail head : Nat)
    (ht : tail < Spec.modulus w) (hh : head < Spec.modulus w)
    (hroom : Spec.wrappingDist w tail head + 1 < Spec.modulus w) :
    Spec.wrappingDist w (Spec.advanceNat w tail) head =
      Spec.wrappingDist w tail head + 1 := by
  have hm : 0 < Spec.modulus w := Spec.modulus_pos w
  let m := Spec.modulus w
  have ht' : tail < m := ht
  have hh' : head < m := hh
  have hroom' : (m + tail - head) % m + 1 < m := by
    unfold Spec.wrappingDist at hroom
    exact hroom
  have hle : head ≤ m + tail :=
    Nat.le_trans (Nat.le_of_lt hh') (Nat.le_add_right m tail)
  have hinc (x : Nat) (hr : x % m + 1 < m) : (x + 1) % m = x % m + 1 := by
    have hrepr := Nat.mod_add_div x m
    have hshift : x % m + m * (x / m) + 1 = x % m + 1 + m * (x / m) := by
      rw [Nat.add_assoc, Nat.add_comm (m * (x / m)) 1, ← Nat.add_assoc]
    have hmod : (x % m + 1 + m * (x / m)) % m = (x % m + 1) % m := by
      rw [Nat.mul_comm m (x / m)]
      exact Nat.add_mul_mod_self_right (x % m + 1) (x / m) m
    have hleft : (x + 1) % m = (x % m + 1 + m * (x / m)) % m :=
      (congrArg (fun n => (n + 1) % m) hrepr.symm).trans (congrArg (fun n => n % m) hshift)
    rw [hleft, hmod, Nat.mod_eq_of_lt hr]
  have hle2 : head ≤ m + (tail + 1) := by
    rw [← Nat.add_assoc m tail 1]
    exact Nat.le_trans hle (Nat.le_add_right (m + tail) 1)
  have hplus : m + tail - head + 1 = m + (tail + 1) - head := by
    have hL : m + tail - head + 1 + head = m + tail + 1 := by
      rw [Nat.add_assoc, Nat.add_comm 1 head, ← Nat.add_assoc, Nat.sub_add_cancel hle]
    have hR : m + (tail + 1) - head + head = m + (tail + 1) := Nat.sub_add_cancel hle2
    have hsame : m + tail + 1 = m + (tail + 1) := by
      rw [Nat.add_assoc, Nat.add_comm tail 1, ← Nat.add_assoc]
    have hjoin : m + tail - head + 1 + head = m + (tail + 1) - head + head := by
      rw [hL, hsame, hR]
    exact Nat.add_right_cancel hjoin
  cases Nat.decLt (tail + 1) m with
  | isTrue hlt =>
    have hadv : Spec.advanceNat w tail = tail + 1 := by
      unfold Spec.advanceNat
      rw [show Spec.modulus w = m from rfl]
      exact Nat.mod_eq_of_lt hlt
    unfold Spec.wrappingDist
    rw [show Spec.modulus w = m from rfl, hadv, ← hplus]
    exact hinc (m + tail - head) hroom'
  | isFalse hge =>
    have heq : tail + 1 = m :=
      Nat.le_antisymm (Nat.succ_le_of_lt ht') (Nat.le_of_not_lt hge)
    have hadv : Spec.advanceNat w tail = 0 := by
      unfold Spec.advanceNat
      rw [show Spec.modulus w = m from rfl, heq, Nat.mod_self]
    have htail : tail = m - 1 := by
      apply Nat.add_right_cancel (m := 1)
      rw [heq, Nat.sub_add_cancel (Nat.succ_le_of_lt hm)]
    have hleH : head ≤ m - 1 := by
      have hm1 : (m - 1) + 1 = m := Nat.sub_add_cancel (Nat.succ_le_of_lt hm)
      rw [← hm1] at hh'
      exact Nat.le_of_lt_succ hh'
    have hdist : Spec.wrappingDist w tail head = m - 1 - head := by
      unfold Spec.wrappingDist
      rw [show Spec.modulus w = m from rfl, htail, Nat.add_sub_assoc hleH, Nat.add_mod_left,
        Nat.mod_eq_of_lt (Nat.lt_of_le_of_lt (Nat.sub_le (m - 1) head)
          (Nat.sub_lt hm (Nat.succ_pos 0)))]
    have hpos : 0 < head := by
      cases Nat.decEq head 0 with
      | isTrue hz =>
        rw [hdist, hz, Nat.sub_zero] at hroom
        have : m - 1 + 1 = m := Nat.sub_add_cancel (Nat.succ_le_of_lt hm)
        rw [this] at hroom
        exact absurd hroom (Nat.lt_irrefl m)
      | isFalse hnz =>
        exact Nat.zero_lt_of_ne_zero hnz
    have hnew : Spec.wrappingDist w 0 head = m - head := by
      unfold Spec.wrappingDist
      rw [show Spec.modulus w = m from rfl, Nat.add_zero,
        Nat.mod_eq_of_lt (Nat.sub_lt hm hpos)]
    have hstep : m - 1 - head + 1 = m - head := by
      apply Nat.add_right_cancel (m := head)
      rw [Nat.add_assoc, Nat.add_comm 1 head, ← Nat.add_assoc, Nat.sub_add_cancel hleH,
        Nat.sub_add_cancel (Nat.le_of_lt hh'), Nat.sub_add_cancel (Nat.succ_le_of_lt hm)]
    rw [hadv, hnew, hdist]
    exact hstep.symm

/-- A not-empty pop decreases the wrapping distance by one. -/
theorem dist_pred (w : IntWidth) (tail head : Nat)
    (ht : tail < Spec.modulus w) (hh : head < Spec.modulus w)
    (hpos : Spec.wrappingDist w tail head ≠ 0) :
    Spec.wrappingDist w tail (Spec.advanceNat w head) + 1 =
      Spec.wrappingDist w tail head := by
  have hm : 0 < Spec.modulus w := Spec.modulus_pos w
  let m := Spec.modulus w
  have ht' : tail < m := ht
  have hh' : head < m := hh
  have hpos' : (m + tail - head) % m ≠ 0 := by
    unfold Spec.wrappingDist at hpos
    rw [show Spec.modulus w = m from rfl] at hpos
    exact hpos
  have hinc (x : Nat) (hr : x % m + 1 < m) : (x + 1) % m = x % m + 1 := by
    have hrepr := Nat.mod_add_div x m
    have hshift : x % m + m * (x / m) + 1 = x % m + 1 + m * (x / m) := by
      rw [Nat.add_assoc, Nat.add_comm (m * (x / m)) 1, ← Nat.add_assoc]
    have hmod : (x % m + 1 + m * (x / m)) % m = (x % m + 1) % m := by
      rw [Nat.mul_comm m (x / m)]
      exact Nat.add_mul_mod_self_right (x % m + 1) (x / m) m
    have hleft : (x + 1) % m = (x % m + 1 + m * (x / m)) % m :=
      (congrArg (fun n => (n + 1) % m) hrepr.symm).trans (congrArg (fun n => n % m) hshift)
    rw [hleft, hmod, Nat.mod_eq_of_lt hr]
  cases Nat.decLt (head + 1) m with
  | isTrue hlt =>
    have hadv : Spec.advanceNat w head = head + 1 := by
      unfold Spec.advanceNat
      rw [show Spec.modulus w = m from rfl]
      exact Nat.mod_eq_of_lt hlt
    have hle1 : head + 1 ≤ m + tail :=
      Nat.le_trans (Nat.succ_le_of_lt hh') (Nat.le_add_right m tail)
    have hle0 : head ≤ m + tail :=
      Nat.le_trans (Nat.le_of_lt hh') (Nat.le_add_right m tail)
    have hstep : m + tail - (head + 1) + 1 = m + tail - head := by
      apply Nat.add_right_cancel (m := head + 1)
      have hL : m + tail - (head + 1) + 1 + (head + 1) = m + tail + 1 := by
        rw [Nat.add_assoc, Nat.add_comm 1 (head + 1), ← Nat.add_assoc,
          Nat.sub_add_cancel hle1]
      have hR : m + tail - head + (head + 1) = m + tail + 1 := by
        rw [← Nat.add_assoc, Nat.sub_add_cancel hle0]
      rw [hL, hR]
    let x := m + tail - (head + 1)
    have hxlt : x % m + 1 < m := by
      have hle : x % m + 1 ≤ m := Nat.succ_le_of_lt (Nat.mod_lt x hm)
      cases Nat.decLt (x % m + 1) m with
      | isTrue h => exact h
      | isFalse hn =>
        have heq : x % m + 1 = m := Nat.le_antisymm hle (Nat.le_of_not_lt hn)
        have hmod0 : (x + 1) % m = 0 := by
          have hrepr := Nat.mod_add_div x m
          have hshift : x % m + m * (x / m) + 1 = m + m * (x / m) := by
            rw [Nat.add_assoc, Nat.add_comm (m * (x / m)) 1, ← Nat.add_assoc, heq]
          rw [← hrepr, hshift, Nat.add_comm, Nat.add_mod_right, Nat.mul_mod_right]
        rw [show x + 1 = m + tail - head from hstep] at hmod0
        exact absurd hmod0 hpos'
    unfold Spec.wrappingDist
    rw [show Spec.modulus w = m from rfl, hadv, ← hstep]
    exact (hinc x hxlt).symm
  | isFalse hge =>
    have heq : head + 1 = m :=
      Nat.le_antisymm (Nat.succ_le_of_lt hh') (Nat.le_of_not_lt hge)
    have hhead : head = m - 1 := by
      apply Nat.add_right_cancel (m := 1)
      rw [heq, Nat.sub_add_cancel (Nat.succ_le_of_lt hm)]
    have hadv : Spec.advanceNat w head = 0 := by
      unfold Spec.advanceNat
      rw [show Spec.modulus w = m from rfl, heq, Nat.mod_self]
    have hform : m + tail - (m - 1) = tail + 1 := by
      have hle : m - 1 ≤ m + tail :=
        Nat.le_trans (Nat.sub_le m 1) (Nat.le_add_right m tail)
      apply Nat.add_right_cancel (m := m - 1)
      rw [Nat.sub_add_cancel hle]
      have hR : tail + 1 + (m - 1) = tail + m := by
        rw [Nat.add_assoc, Nat.add_comm 1 (m - 1), Nat.sub_add_cancel (Nat.succ_le_of_lt hm)]
      rw [hR, Nat.add_comm tail m]
    have hlt1 : tail + 1 < m := by
      have hle : tail + 1 ≤ m := Nat.succ_le_of_lt ht'
      cases Nat.decLt (tail + 1) m with
      | isTrue h => exact h
      | isFalse hn =>
        have he : tail + 1 = m := Nat.le_antisymm hle (Nat.le_of_not_lt hn)
        have hold : (m + tail - head) % m = 0 := by
          rw [hhead, hform, he, Nat.mod_self]
        exact absurd hold hpos'
    have hold : Spec.wrappingDist w tail head = tail + 1 := by
      unfold Spec.wrappingDist
      rw [show Spec.modulus w = m from rfl, hhead, hform, Nat.mod_eq_of_lt hlt1]
    have hnew : Spec.wrappingDist w tail 0 = tail := by
      unfold Spec.wrappingDist
      rw [show Spec.modulus w = m from rfl, Nat.sub_zero, Nat.add_mod_left,
        Nat.mod_eq_of_lt ht']
    rw [hadv, hnew, hold]

-- The symbolic runs. Body order is the `--select` order in verify-anneal-ring.sh:
-- for each of word16, word32, word64: len, is_empty, is_full, advance,
-- advance_tail, advance_head.

theorem run0 :
    symProgRunSteps (entryProgForBody Captured.program 0) 48
      (symProgEntry 0 Captured.body_0 [v 0 .i16, v 1 .i16]) =
      .ret (.scalar (.binOp .sub (.var 0 .i16 false) (.var 1 .i16 false))) [] := by
  rfl

theorem run1 :
    symProgRunSteps (entryProgForBody Captured.program 1) 48
      (symProgEntry 1 Captured.body_1 [v 0 .i16, v 1 .i16]) =
      .ret (.bool (.cmp .eq (.var 0 .i16 false) (.var 1 .i16 false))) [] := by
  rfl

theorem run2 :
    symProgRunSteps (entryProgForBody Captured.program 2) 48
      (symProgEntry 2 Captured.body_2 [v 0 .i16, v 1 .i16, v 2 .i16]) =
      .ret (.bool (.cmp .eq
        (.binOp .sub (.var 0 .i16 false) (.var 1 .i16 false))
        (.var 2 .i16 false))) [] := by
  rfl

theorem run3 :
    symProgRunSteps (entryProgForBody Captured.program 3) 48
      (symProgEntry 3 Captured.body_3 [v 0 .i16]) =
      .ret (.scalar (.binOp .add (.var 0 .i16 false) (one .i16))) [] := by
  rfl

theorem run4 :
    symProgRunSteps (entryProgForBody Captured.program 4) 48
      (symProgEntry 4 Captured.body_4 [v 0 .i16, v 1 .i16, v 2 .i16]) =
      .ret (.scalar (.binOp .add (.var 0 .i16 false) (one .i16))) [] := by
  rfl

theorem run5 :
    symProgRunSteps (entryProgForBody Captured.program 5) 48
      (symProgEntry 5 Captured.body_5 [v 0 .i16, v 1 .i16]) =
      .ret (.scalar (.binOp .add (.var 0 .i16 false) (one .i16))) [] := by
  rfl

theorem run6 :
    symProgRunSteps (entryProgForBody Captured.program 6) 48
      (symProgEntry 6 Captured.body_6 [v 0 .i32, v 1 .i32]) =
      .ret (.scalar (.binOp .sub (.var 0 .i32 false) (.var 1 .i32 false))) [] := by
  rfl

theorem run7 :
    symProgRunSteps (entryProgForBody Captured.program 7) 48
      (symProgEntry 7 Captured.body_7 [v 0 .i32, v 1 .i32]) =
      .ret (.bool (.cmp .eq (.var 0 .i32 false) (.var 1 .i32 false))) [] := by
  rfl

theorem run8 :
    symProgRunSteps (entryProgForBody Captured.program 8) 48
      (symProgEntry 8 Captured.body_8 [v 0 .i32, v 1 .i32, v 2 .i32]) =
      .ret (.bool (.cmp .eq
        (.binOp .sub (.var 0 .i32 false) (.var 1 .i32 false))
        (.var 2 .i32 false))) [] := by
  rfl

theorem run9 :
    symProgRunSteps (entryProgForBody Captured.program 9) 48
      (symProgEntry 9 Captured.body_9 [v 0 .i32]) =
      .ret (.scalar (.binOp .add (.var 0 .i32 false) (one .i32))) [] := by
  rfl

theorem run10 :
    symProgRunSteps (entryProgForBody Captured.program 10) 48
      (symProgEntry 10 Captured.body_10 [v 0 .i32, v 1 .i32, v 2 .i32]) =
      .ret (.scalar (.binOp .add (.var 0 .i32 false) (one .i32))) [] := by
  rfl

theorem run11 :
    symProgRunSteps (entryProgForBody Captured.program 11) 48
      (symProgEntry 11 Captured.body_11 [v 0 .i32, v 1 .i32]) =
      .ret (.scalar (.binOp .add (.var 0 .i32 false) (one .i32))) [] := by
  rfl

theorem run12 :
    symProgRunSteps (entryProgForBody Captured.program 12) 48
      (symProgEntry 12 Captured.body_12 [v 0 .i64, v 1 .i64]) =
      .ret (.scalar (.binOp .sub (.var 0 .i64 false) (.var 1 .i64 false))) [] := by
  rfl

theorem run13 :
    symProgRunSteps (entryProgForBody Captured.program 13) 48
      (symProgEntry 13 Captured.body_13 [v 0 .i64, v 1 .i64]) =
      .ret (.bool (.cmp .eq (.var 0 .i64 false) (.var 1 .i64 false))) [] := by
  rfl

theorem run14 :
    symProgRunSteps (entryProgForBody Captured.program 14) 48
      (symProgEntry 14 Captured.body_14 [v 0 .i64, v 1 .i64, v 2 .i64]) =
      .ret (.bool (.cmp .eq
        (.binOp .sub (.var 0 .i64 false) (.var 1 .i64 false))
        (.var 2 .i64 false))) [] := by
  rfl

theorem run15 :
    symProgRunSteps (entryProgForBody Captured.program 15) 48
      (symProgEntry 15 Captured.body_15 [v 0 .i64]) =
      .ret (.scalar (.binOp .add (.var 0 .i64 false) (one .i64))) [] := by
  rfl

theorem run16 :
    symProgRunSteps (entryProgForBody Captured.program 16) 48
      (symProgEntry 16 Captured.body_16 [v 0 .i64, v 1 .i64, v 2 .i64]) =
      .ret (.scalar (.binOp .add (.var 0 .i64 false) (one .i64))) [] := by
  rfl

theorem run17 :
    symProgRunSteps (entryProgForBody Captured.program 17) 48
      (symProgEntry 17 Captured.body_17 [v 0 .i64, v 1 .i64]) =
      .ret (.scalar (.binOp .add (.var 0 .i64 false) (one .i64))) [] := by
  rfl

theorem getElem?_none_of_length {α : Type} :
    (xs : List α) → (i : Nat) → xs.length ≤ i →
      Trusted.MirSemantics.getElem? xs i = none
  | [], _, _ => by
      unfold Trusted.MirSemantics.getElem?
      rfl
  | _ :: _, 0, h => by
      simp at h
  | _ :: xs, i + 1, h => by
      unfold Trusted.MirSemantics.getElem?
      exact getElem?_none_of_length xs i (Nat.le_of_succ_le_succ h)

/-- The eighteen selected bodies are the counter operations, in select order. -/
-- The rest of the behavioral proof is filled in after the runs elaborate.
-- `verify` is completed in the same file once `len_at` and its siblings typecheck.

theorem len_at (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false])
    (hRun : symProgRunSteps (entryProgForBody Captured.program defId) 48
      (symProgEntry defId body [v 0 w, v 1 w]) =
      .ret (.scalar (.binOp .sub (.var 0 w false) (.var 1 w false))) []) :
    Spec.lenLaw Captured.program defId body w := by
  intro tail head ht hh hArgs
  have hvT : checkVal (Spec.scalar w tail) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact ht)
  have hvH : checkVal (Spec.scalar w head) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact hh)
  let env := env2 (Spec.scalar w tail) (Spec.scalar w head)
  have hMap : [v 0 w, v 1 w].map (SymVal.eval env) =
      [Spec.scalar w tail, Spec.scalar w head] := by
    show [SymVal.eval env (v 0 w), SymVal.eval env (v 1 w)] = _
    unfold v SymVal.eval Spec.scalar
    rw [var_eval (id := 0) (b := tail) (env := env) rfl hvT,
      var_eval (id := 1) (b := head) (env := env) rfl hvH]
  have hValid : ValidEntryArgs body ([v 0 w, v 1 w].map (SymVal.eval env)) := by
    unfold ValidEntryArgs
    rw [hMap, hParams]
    exact match2 tail head hvT hvH
  have hBeh := symProgRunSteps_entry_behavior hBody hAdm env hValid hRun (condsNil env)
  rw [hMap] at hBeh
  have hSub := sub_eval w tail head env ht hh rfl rfl hvT hvH
  have hCast :
      SymVal.eval env (.scalar (SymScalar.binOp .sub (.var 0 w false) (.var 1 w false))) =
        .scalar ((SymScalar.binOp .sub (.var 0 w false) (.var 1 w false)).eval env) := rfl
  rw [hCast, hSub] at hBeh
  exact ⟨hBeh.1, hBeh.2.1, hBeh.2.2.1⟩

theorem empty_at (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false])
    (hRun : symProgRunSteps (entryProgForBody Captured.program defId) 48
      (symProgEntry defId body [v 0 w, v 1 w]) =
      .ret (.bool (.cmp .eq (.var 0 w false) (.var 1 w false))) []) :
    Spec.emptyLaw Captured.program defId body w := by
  intro tail head ht hh hArgs
  have hvT : checkVal (Spec.scalar w tail) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact ht)
  have hvH : checkVal (Spec.scalar w head) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact hh)
  let env := env2 (Spec.scalar w tail) (Spec.scalar w head)
  have hMap : [v 0 w, v 1 w].map (SymVal.eval env) =
      [Spec.scalar w tail, Spec.scalar w head] := by
    show [SymVal.eval env (v 0 w), SymVal.eval env (v 1 w)] = _
    unfold v SymVal.eval Spec.scalar
    rw [var_eval (id := 0) (b := tail) (env := env) rfl hvT,
      var_eval (id := 1) (b := head) (env := env) rfl hvH]
  have hValid : ValidEntryArgs body ([v 0 w, v 1 w].map (SymVal.eval env)) := by
    unfold ValidEntryArgs
    rw [hMap, hParams]
    exact match2 tail head hvT hvH
  have hBeh := symProgRunSteps_entry_behavior hBody hAdm env hValid hRun (condsNil env)
  rw [hMap] at hBeh
  have hEq := eq_eval w tail head env ht hh rfl rfl hvT hvH
  have hCast :
      SymVal.eval env (.bool (SymBool.cmp .eq (.var 0 w false) (.var 1 w false))) =
        .bool ((SymBool.cmp .eq (.var 0 w false) (.var 1 w false)).eval env) := rfl
  rw [hCast, hEq] at hBeh
  exact ⟨dist_zero_iff w tail.toNat head.toNat ht hh, hBeh.1, hBeh.2.1, hBeh.2.2.1⟩

theorem full_at (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false, .int w false])
    (hRun : symProgRunSteps (entryProgForBody Captured.program defId) 48
      (symProgEntry defId body [v 0 w, v 1 w, v 2 w]) =
      .ret (.bool (.cmp .eq
        (.binOp .sub (.var 0 w false) (.var 1 w false))
        (.var 2 w false))) []) :
    Spec.fullLaw Captured.program defId body w := by
  intro tail head cap ht hh hc hArgs
  have hvT : checkVal (Spec.scalar w tail) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact ht)
  have hvH : checkVal (Spec.scalar w head) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact hh)
  have hvC : checkVal (Spec.scalar w cap) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact hc)
  let env := env3 (Spec.scalar w tail) (Spec.scalar w head) (Spec.scalar w cap)
  have hMap : [v 0 w, v 1 w, v 2 w].map (SymVal.eval env) =
      [Spec.scalar w tail, Spec.scalar w head, Spec.scalar w cap] := by
    show [SymVal.eval env (v 0 w), SymVal.eval env (v 1 w), SymVal.eval env (v 2 w)] = _
    unfold v SymVal.eval Spec.scalar
    rw [var_eval (id := 0) (b := tail) (env := env) rfl hvT,
      var_eval (id := 1) (b := head) (env := env) rfl hvH,
      var_eval (id := 2) (b := cap) (env := env) rfl hvC]
  have hValid : ValidEntryArgs body ([v 0 w, v 1 w, v 2 w].map (SymVal.eval env)) := by
    unfold ValidEntryArgs
    rw [hMap, hParams]
    exact match3 tail head cap hvT hvH hvC
  have hBeh := symProgRunSteps_entry_behavior hBody hAdm env hValid hRun (condsNil env)
  rw [hMap] at hBeh
  have hEq := full_eval w tail head cap env ht hh hc rfl rfl rfl hvT hvH hvC
  have hCast :
      SymVal.eval env (.bool (SymBool.cmp .eq
          (.binOp .sub (.var 0 w false) (.var 1 w false))
          (.var 2 w false))) =
        .bool ((SymBool.cmp .eq
          (.binOp .sub (.var 0 w false) (.var 1 w false))
          (.var 2 w false)).eval env) := rfl
  rw [hCast, hEq] at hBeh
  exact ⟨hBeh.1, hBeh.2.1, hBeh.2.2.1⟩

theorem advance_at (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) = [.int w false])
    (hRun : symProgRunSteps (entryProgForBody Captured.program defId) 48
      (symProgEntry defId body [v 0 w]) =
      .ret (.scalar (.binOp .add (.var 0 w false) (one w))) [])
    (hw : w = .i16 ∨ w = .i32 ∨ w = .i64) :
    Spec.advanceLaw Captured.program defId body w := by
  intro cursor hc hArgs
  have hv : checkVal (Spec.scalar w cursor) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact hc)
  let env := env1 (Spec.scalar w cursor)
  have hMap : [v 0 w].map (SymVal.eval env) = [Spec.scalar w cursor] := by
    show [SymVal.eval env (v 0 w)] = _
    unfold v SymVal.eval Spec.scalar
    rw [var_eval (id := 0) (b := cursor) (env := env) rfl hv]
  have hValid : ValidEntryArgs body ([v 0 w].map (SymVal.eval env)) := by
    unfold ValidEntryArgs
    rw [hMap, hParams]
    exact match1 cursor hv
  have hBeh := symProgRunSteps_entry_behavior hBody hAdm env hValid hRun (condsNil env)
  rw [hMap] at hBeh
  have hAdd := add1_eval w cursor env hc rfl hv hw
  have hCast :
      SymVal.eval env (.scalar (SymScalar.binOp .add (.var 0 w false) (one w))) =
        .scalar ((SymScalar.binOp .add (.var 0 w false) (one w)).eval env) := rfl
  rw [hCast, hAdd] at hBeh
  exact ⟨hBeh.1, hBeh.2.1, hBeh.2.2.1⟩

theorem tail_at (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false, .int w false])
    (hRun : symProgRunSteps (entryProgForBody Captured.program defId) 48
      (symProgEntry defId body [v 0 w, v 1 w, v 2 w]) =
      .ret (.scalar (.binOp .add (.var 0 w false) (one w))) [])
    (hw : w = .i16 ∨ w = .i32 ∨ w = .i64) :
    Spec.advanceTailLaw Captured.program defId body w := by
  intro tail head cap ht hh hc hArgs
  have hvT : checkVal (Spec.scalar w tail) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact ht)
  have hvH : checkVal (Spec.scalar w head) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact hh)
  have hvC : checkVal (Spec.scalar w cap) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact hc)
  let env := env3 (Spec.scalar w tail) (Spec.scalar w head) (Spec.scalar w cap)
  have hMap : [v 0 w, v 1 w, v 2 w].map (SymVal.eval env) =
      [Spec.scalar w tail, Spec.scalar w head, Spec.scalar w cap] := by
    show [SymVal.eval env (v 0 w), SymVal.eval env (v 1 w), SymVal.eval env (v 2 w)] = _
    unfold v SymVal.eval Spec.scalar
    rw [var_eval (id := 0) (b := tail) (env := env) rfl hvT,
      var_eval (id := 1) (b := head) (env := env) rfl hvH,
      var_eval (id := 2) (b := cap) (env := env) rfl hvC]
  have hValid : ValidEntryArgs body ([v 0 w, v 1 w, v 2 w].map (SymVal.eval env)) := by
    unfold ValidEntryArgs
    rw [hMap, hParams]
    exact match3 tail head cap hvT hvH hvC
  have hBeh := symProgRunSteps_entry_behavior hBody hAdm env hValid hRun (condsNil env)
  rw [hMap] at hBeh
  have hAdd := add1_eval w tail env ht rfl hvT hw
  have hCast :
      SymVal.eval env (.scalar (SymScalar.binOp .add (.var 0 w false) (one w))) =
        .scalar ((SymScalar.binOp .add (.var 0 w false) (one w)).eval env) := rfl
  rw [hCast, hAdd] at hBeh
  refine ⟨hBeh.1, hBeh.2.1, hBeh.2.2.1, ?_⟩
  intro _ hlt
  exact dist_succ w tail.toNat head.toNat ht hh
    (Nat.lt_of_le_of_lt (Nat.succ_le_of_lt hlt) hc)

theorem head_at (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false])
    (hRun : symProgRunSteps (entryProgForBody Captured.program defId) 48
      (symProgEntry defId body [v 0 w, v 1 w]) =
      .ret (.scalar (.binOp .add (.var 0 w false) (one w))) [])
    (hw : w = .i16 ∨ w = .i32 ∨ w = .i64) :
    Spec.advanceHeadLaw Captured.program defId body w := by
  intro head tail hh ht hArgs
  have hvH : checkVal (Spec.scalar w head) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact hh)
  have hvT : checkVal (Spec.scalar w tail) (.int w false) = true :=
    checkVal_scalar_of_toNat_lt (w := w) (s := false) (by rw [modulus_eq]; exact ht)
  let env := env2 (Spec.scalar w head) (Spec.scalar w tail)
  have hMap : [v 0 w, v 1 w].map (SymVal.eval env) =
      [Spec.scalar w head, Spec.scalar w tail] := by
    show [SymVal.eval env (v 0 w), SymVal.eval env (v 1 w)] = _
    unfold v SymVal.eval Spec.scalar
    rw [var_eval (id := 0) (b := head) (env := env) rfl hvH,
      var_eval (id := 1) (b := tail) (env := env) rfl hvT]
  have hValid : ValidEntryArgs body ([v 0 w, v 1 w].map (SymVal.eval env)) := by
    unfold ValidEntryArgs
    rw [hMap, hParams]
    exact match2 head tail hvH hvT
  have hBeh := symProgRunSteps_entry_behavior hBody hAdm env hValid hRun (condsNil env)
  rw [hMap] at hBeh
  have hAdd := add1_eval w head env hh rfl hvH hw
  have hCast :
      SymVal.eval env (.scalar (SymScalar.binOp .add (.var 0 w false) (one w))) =
        .scalar ((SymScalar.binOp .add (.var 0 w false) (one w)).eval env) := rfl
  rw [hCast, hAdd] at hBeh
  refine ⟨hBeh.1, hBeh.2.1, hBeh.2.2.1, ?_⟩
  intro hne
  exact dist_pred w tail.toNat head.toNat ht hh hne

theorem wf_len (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false])
    (hLaw : Spec.lenLaw Captured.program defId body w) :
    BodyVerified Captured.program defId body (Spec.specs.safety body.identity) := by
  refine ⟨hBody, hAdm, ?_⟩
  intro args hValid _
  unfold ValidEntryArgs at hValid
  rw [hParams] at hValid
  have hA := args2 w args hValid
  cases hA with
  | intro tail rest =>
    cases rest with
    | intro head hpack =>
      cases hpack with
      | intro hEq hpack =>
        cases hpack with
        | intro ht hh =>
          subst hEq
          have hArgs :
              ValidEntryArgs body [Spec.scalar w tail, Spec.scalar w head] := by
            unfold ValidEntryArgs
            rw [hParams]
            exact hValid
          exact (hLaw tail head ht hh hArgs).1

theorem wf_empty (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false])
    (hLaw : Spec.emptyLaw Captured.program defId body w) :
    BodyVerified Captured.program defId body (Spec.specs.safety body.identity) := by
  refine ⟨hBody, hAdm, ?_⟩
  intro args hValid _
  unfold ValidEntryArgs at hValid
  rw [hParams] at hValid
  have hA := args2 w args hValid
  cases hA with
  | intro tail rest =>
    cases rest with
    | intro head hpack =>
      cases hpack with
      | intro hEq hpack =>
        cases hpack with
        | intro ht hh =>
          subst hEq
          have hArgs :
              ValidEntryArgs body [Spec.scalar w tail, Spec.scalar w head] := by
            unfold ValidEntryArgs
            rw [hParams]
            exact hValid
          exact (hLaw tail head ht hh hArgs).2.1

theorem wf_full (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false, .int w false])
    (hLaw : Spec.fullLaw Captured.program defId body w) :
    BodyVerified Captured.program defId body (Spec.specs.safety body.identity) := by
  refine ⟨hBody, hAdm, ?_⟩
  intro args hValid _
  unfold ValidEntryArgs at hValid
  rw [hParams] at hValid
  have hA := args3 w args hValid
  cases hA with
  | intro tail rest =>
    cases rest with
    | intro head rest2 =>
      cases rest2 with
      | intro cap hpack =>
        cases hpack with
        | intro hEq hpack =>
          cases hpack with
          | intro ht hpack =>
            cases hpack with
            | intro hh hc =>
              subst hEq
              have hArgs : ValidEntryArgs body
                  [Spec.scalar w tail, Spec.scalar w head, Spec.scalar w cap] := by
                unfold ValidEntryArgs
                rw [hParams]
                exact hValid
              exact (hLaw tail head cap ht hh hc hArgs).1

theorem wf_advance (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) = [.int w false])
    (hLaw : Spec.advanceLaw Captured.program defId body w) :
    BodyVerified Captured.program defId body (Spec.specs.safety body.identity) := by
  refine ⟨hBody, hAdm, ?_⟩
  intro args hValid _
  unfold ValidEntryArgs at hValid
  rw [hParams] at hValid
  have hA := args1 w args hValid
  cases hA with
  | intro bits hpack =>
    cases hpack with
    | intro hEq hc =>
      subst hEq
      have hArgs : ValidEntryArgs body [Spec.scalar w bits] := by
        unfold ValidEntryArgs
        rw [hParams]
        exact hValid
      exact (hLaw bits hc hArgs).1

theorem wf_tail (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false, .int w false])
    (hLaw : Spec.advanceTailLaw Captured.program defId body w) :
    BodyVerified Captured.program defId body (Spec.specs.safety body.identity) := by
  refine ⟨hBody, hAdm, ?_⟩
  intro args hValid _
  unfold ValidEntryArgs at hValid
  rw [hParams] at hValid
  have hA := args3 w args hValid
  cases hA with
  | intro tail rest =>
    cases rest with
    | intro head rest2 =>
      cases rest2 with
      | intro cap hpack =>
        cases hpack with
        | intro hEq hpack =>
          cases hpack with
          | intro ht hpack =>
            cases hpack with
            | intro hh hc =>
              subst hEq
              have hArgs : ValidEntryArgs body
                  [Spec.scalar w tail, Spec.scalar w head, Spec.scalar w cap] := by
                unfold ValidEntryArgs
                rw [hParams]
                exact hValid
              exact (hLaw tail head cap ht hh hc hArgs).1

theorem wf_head (w : IntWidth) (defId : Nat) (body : Body)
    (hBody : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body)
    (hAdm : BodyStaticAdmitted Captured.program body = true)
    (hParams : ((body.locals.drop 1).take body.argumentCount) =
      [.int w false, .int w false])
    (hLaw : Spec.advanceHeadLaw Captured.program defId body w) :
    BodyVerified Captured.program defId body (Spec.specs.safety body.identity) := by
  refine ⟨hBody, hAdm, ?_⟩
  intro args hValid _
  unfold ValidEntryArgs at hValid
  rw [hParams] at hValid
  have hA := args2 w args hValid
  cases hA with
  | intro head rest =>
    cases rest with
    | intro tail hpack =>
      cases hpack with
      | intro hEq hpack =>
        cases hpack with
        | intro hh ht =>
          subst hEq
          have hArgs :
              ValidEntryArgs body [Spec.scalar w head, Spec.scalar w tail] := by
            unfold ValidEntryArgs
            rw [hParams]
            exact hValid
          exact (hLaw head tail hh ht hArgs).1

theorem each (defId : Nat) (body : Body)
    (hGet : Trusted.MirSemantics.getElem? Captured.program.bodies defId = some body) :
    BodyVerified Captured.program defId body (Spec.specs.safety body.identity) ∧
      (match Spec.parse body.identity with
        | some (w, op) => Spec.law Captured.program defId body w op
        | none => False) := by
  cases defId with
  | zero =>
    have hIdx :
        Trusted.MirSemantics.getElem? Captured.program.bodies 0 =
          some Captured.body_0 := by rfl
    rw [hIdx] at hGet
    injection hGet with hEq
    subst hEq
    have hAdm : BodyStaticAdmitted Captured.program Captured.body_0 = true := by
      decide
    have hParams :
        ((Captured.body_0.locals.drop 1).take Captured.body_0.argumentCount) =
          [.int .i16 false, .int .i16 false] := by rfl
    have hLaw := len_at .i16 0 Captured.body_0 hIdx hAdm hParams run0
    refine ⟨wf_len .i16 0 Captured.body_0 hIdx hAdm hParams hLaw, ?_⟩
    have hId : Captured.body_0.identity = "rust-path-v1::word16::len" := by decide
    unfold Spec.parse
    rw [hId]
    exact hLaw
  | succ d1 =>
    cases d1 with
    | zero =>
      have hIdx :
          Trusted.MirSemantics.getElem? Captured.program.bodies 1 =
            some Captured.body_1 := by rfl
      rw [hIdx] at hGet
      injection hGet with hEq
      subst hEq
      have hAdm : BodyStaticAdmitted Captured.program Captured.body_1 = true := by
        decide
      have hParams :
          ((Captured.body_1.locals.drop 1).take Captured.body_1.argumentCount) =
            [.int .i16 false, .int .i16 false] := by rfl
      have hLaw := empty_at .i16 1 Captured.body_1 hIdx hAdm hParams run1
      refine ⟨wf_empty .i16 1 Captured.body_1 hIdx hAdm hParams hLaw, ?_⟩
      have hId : Captured.body_1.identity = "rust-path-v1::word16::is_empty" := by decide
      unfold Spec.parse
      rw [hId]
      exact hLaw
    | succ d2 =>
      cases d2 with
      | zero =>
        have hIdx :
            Trusted.MirSemantics.getElem? Captured.program.bodies 2 =
              some Captured.body_2 := by rfl
        rw [hIdx] at hGet
        injection hGet with hEq
        subst hEq
        have hAdm : BodyStaticAdmitted Captured.program Captured.body_2 = true := by
          decide
        have hParams :
            ((Captured.body_2.locals.drop 1).take Captured.body_2.argumentCount) =
              [.int .i16 false, .int .i16 false, .int .i16 false] := by rfl
        have hLaw := full_at .i16 2 Captured.body_2 hIdx hAdm hParams run2
        refine ⟨wf_full .i16 2 Captured.body_2 hIdx hAdm hParams hLaw, ?_⟩
        have hId : Captured.body_2.identity = "rust-path-v1::word16::is_full" := by decide
        unfold Spec.parse
        rw [hId]
        exact hLaw
      | succ d3 =>
        cases d3 with
        | zero =>
          have hIdx :
              Trusted.MirSemantics.getElem? Captured.program.bodies 3 =
                some Captured.body_3 := by rfl
          rw [hIdx] at hGet
          injection hGet with hEq
          subst hEq
          have hAdm : BodyStaticAdmitted Captured.program Captured.body_3 = true := by
            decide
          have hParams :
              ((Captured.body_3.locals.drop 1).take Captured.body_3.argumentCount) =
                [.int .i16 false] := by rfl
          have hLaw := advance_at .i16 3 Captured.body_3 hIdx hAdm hParams run3 (Or.inl rfl)
          refine ⟨wf_advance .i16 3 Captured.body_3 hIdx hAdm hParams hLaw, ?_⟩
          have hId : Captured.body_3.identity = "rust-path-v1::word16::advance" := by decide
          unfold Spec.parse
          rw [hId]
          exact hLaw
        | succ d4 =>
          cases d4 with
          | zero =>
            have hIdx :
                Trusted.MirSemantics.getElem? Captured.program.bodies 4 =
                  some Captured.body_4 := by rfl
            rw [hIdx] at hGet
            injection hGet with hEq
            subst hEq
            have hAdm : BodyStaticAdmitted Captured.program Captured.body_4 = true := by
              decide
            have hParams :
                ((Captured.body_4.locals.drop 1).take Captured.body_4.argumentCount) =
                  [.int .i16 false, .int .i16 false, .int .i16 false] := by rfl
            have hLaw := tail_at .i16 4 Captured.body_4 hIdx hAdm hParams run4 (Or.inl rfl)
            refine ⟨wf_tail .i16 4 Captured.body_4 hIdx hAdm hParams hLaw, ?_⟩
            have hId : Captured.body_4.identity = "rust-path-v1::word16::advance_tail" := by decide
            unfold Spec.parse
            rw [hId]
            exact hLaw
          | succ d5 =>
            cases d5 with
            | zero =>
              have hIdx :
                  Trusted.MirSemantics.getElem? Captured.program.bodies 5 =
                    some Captured.body_5 := by rfl
              rw [hIdx] at hGet
              injection hGet with hEq
              subst hEq
              have hAdm : BodyStaticAdmitted Captured.program Captured.body_5 = true := by
                decide
              have hParams :
                  ((Captured.body_5.locals.drop 1).take Captured.body_5.argumentCount) =
                    [.int .i16 false, .int .i16 false] := by rfl
              have hLaw := head_at .i16 5 Captured.body_5 hIdx hAdm hParams run5 (Or.inl rfl)
              refine ⟨wf_head .i16 5 Captured.body_5 hIdx hAdm hParams hLaw, ?_⟩
              have hId : Captured.body_5.identity = "rust-path-v1::word16::advance_head" := by decide
              unfold Spec.parse
              rw [hId]
              exact hLaw
            | succ d6 =>
              cases d6 with
              | zero =>
                have hIdx :
                    Trusted.MirSemantics.getElem? Captured.program.bodies 6 =
                      some Captured.body_6 := by rfl
                rw [hIdx] at hGet
                injection hGet with hEq
                subst hEq
                have hAdm : BodyStaticAdmitted Captured.program Captured.body_6 = true := by
                  decide
                have hParams :
                    ((Captured.body_6.locals.drop 1).take Captured.body_6.argumentCount) =
                      [.int .i32 false, .int .i32 false] := by rfl
                have hLaw := len_at .i32 6 Captured.body_6 hIdx hAdm hParams run6
                refine ⟨wf_len .i32 6 Captured.body_6 hIdx hAdm hParams hLaw, ?_⟩
                have hId : Captured.body_6.identity = "rust-path-v1::word32::len" := by decide
                unfold Spec.parse
                rw [hId]
                exact hLaw
              | succ d7 =>
                cases d7 with
                | zero =>
                  have hIdx :
                      Trusted.MirSemantics.getElem? Captured.program.bodies 7 =
                        some Captured.body_7 := by rfl
                  rw [hIdx] at hGet
                  injection hGet with hEq
                  subst hEq
                  have hAdm : BodyStaticAdmitted Captured.program Captured.body_7 = true := by
                    decide
                  have hParams :
                      ((Captured.body_7.locals.drop 1).take Captured.body_7.argumentCount) =
                        [.int .i32 false, .int .i32 false] := by rfl
                  have hLaw := empty_at .i32 7 Captured.body_7 hIdx hAdm hParams run7
                  refine ⟨wf_empty .i32 7 Captured.body_7 hIdx hAdm hParams hLaw, ?_⟩
                  have hId : Captured.body_7.identity = "rust-path-v1::word32::is_empty" := by decide
                  unfold Spec.parse
                  rw [hId]
                  exact hLaw
                | succ d8 =>
                  cases d8 with
                  | zero =>
                    have hIdx :
                        Trusted.MirSemantics.getElem? Captured.program.bodies 8 =
                          some Captured.body_8 := by rfl
                    rw [hIdx] at hGet
                    injection hGet with hEq
                    subst hEq
                    have hAdm : BodyStaticAdmitted Captured.program Captured.body_8 = true := by
                      decide
                    have hParams :
                        ((Captured.body_8.locals.drop 1).take Captured.body_8.argumentCount) =
                          [.int .i32 false, .int .i32 false, .int .i32 false] := by rfl
                    have hLaw := full_at .i32 8 Captured.body_8 hIdx hAdm hParams run8
                    refine ⟨wf_full .i32 8 Captured.body_8 hIdx hAdm hParams hLaw, ?_⟩
                    have hId : Captured.body_8.identity = "rust-path-v1::word32::is_full" := by decide
                    unfold Spec.parse
                    rw [hId]
                    exact hLaw
                  | succ d9 =>
                    cases d9 with
                    | zero =>
                      have hIdx :
                          Trusted.MirSemantics.getElem? Captured.program.bodies 9 =
                            some Captured.body_9 := by rfl
                      rw [hIdx] at hGet
                      injection hGet with hEq
                      subst hEq
                      have hAdm : BodyStaticAdmitted Captured.program Captured.body_9 = true := by
                        decide
                      have hParams :
                          ((Captured.body_9.locals.drop 1).take Captured.body_9.argumentCount) =
                            [.int .i32 false] := by rfl
                      have hLaw := advance_at .i32 9 Captured.body_9 hIdx hAdm hParams run9 (Or.inr (Or.inl rfl))
                      refine ⟨wf_advance .i32 9 Captured.body_9 hIdx hAdm hParams hLaw, ?_⟩
                      have hId : Captured.body_9.identity = "rust-path-v1::word32::advance" := by decide
                      unfold Spec.parse
                      rw [hId]
                      exact hLaw
                    | succ d10 =>
                      cases d10 with
                      | zero =>
                        have hIdx :
                            Trusted.MirSemantics.getElem? Captured.program.bodies 10 =
                              some Captured.body_10 := by rfl
                        rw [hIdx] at hGet
                        injection hGet with hEq
                        subst hEq
                        have hAdm : BodyStaticAdmitted Captured.program Captured.body_10 = true := by
                          decide
                        have hParams :
                            ((Captured.body_10.locals.drop 1).take Captured.body_10.argumentCount) =
                              [.int .i32 false, .int .i32 false, .int .i32 false] := by rfl
                        have hLaw := tail_at .i32 10 Captured.body_10 hIdx hAdm hParams run10 (Or.inr (Or.inl rfl))
                        refine ⟨wf_tail .i32 10 Captured.body_10 hIdx hAdm hParams hLaw, ?_⟩
                        have hId : Captured.body_10.identity = "rust-path-v1::word32::advance_tail" := by decide
                        unfold Spec.parse
                        rw [hId]
                        exact hLaw
                      | succ d11 =>
                        cases d11 with
                        | zero =>
                          have hIdx :
                              Trusted.MirSemantics.getElem? Captured.program.bodies 11 =
                                some Captured.body_11 := by rfl
                          rw [hIdx] at hGet
                          injection hGet with hEq
                          subst hEq
                          have hAdm : BodyStaticAdmitted Captured.program Captured.body_11 = true := by
                            decide
                          have hParams :
                              ((Captured.body_11.locals.drop 1).take Captured.body_11.argumentCount) =
                                [.int .i32 false, .int .i32 false] := by rfl
                          have hLaw := head_at .i32 11 Captured.body_11 hIdx hAdm hParams run11 (Or.inr (Or.inl rfl))
                          refine ⟨wf_head .i32 11 Captured.body_11 hIdx hAdm hParams hLaw, ?_⟩
                          have hId : Captured.body_11.identity = "rust-path-v1::word32::advance_head" := by decide
                          unfold Spec.parse
                          rw [hId]
                          exact hLaw
                        | succ d12 =>
                          cases d12 with
                          | zero =>
                            have hIdx :
                                Trusted.MirSemantics.getElem? Captured.program.bodies 12 =
                                  some Captured.body_12 := by rfl
                            rw [hIdx] at hGet
                            injection hGet with hEq
                            subst hEq
                            have hAdm : BodyStaticAdmitted Captured.program Captured.body_12 = true := by
                              decide
                            have hParams :
                                ((Captured.body_12.locals.drop 1).take Captured.body_12.argumentCount) =
                                  [.int .i64 false, .int .i64 false] := by rfl
                            have hLaw := len_at .i64 12 Captured.body_12 hIdx hAdm hParams run12
                            refine ⟨wf_len .i64 12 Captured.body_12 hIdx hAdm hParams hLaw, ?_⟩
                            have hId : Captured.body_12.identity = "rust-path-v1::word64::len" := by decide
                            unfold Spec.parse
                            rw [hId]
                            exact hLaw
                          | succ d13 =>
                            cases d13 with
                            | zero =>
                              have hIdx :
                                  Trusted.MirSemantics.getElem? Captured.program.bodies 13 =
                                    some Captured.body_13 := by rfl
                              rw [hIdx] at hGet
                              injection hGet with hEq
                              subst hEq
                              have hAdm : BodyStaticAdmitted Captured.program Captured.body_13 = true := by
                                decide
                              have hParams :
                                  ((Captured.body_13.locals.drop 1).take Captured.body_13.argumentCount) =
                                    [.int .i64 false, .int .i64 false] := by rfl
                              have hLaw := empty_at .i64 13 Captured.body_13 hIdx hAdm hParams run13
                              refine ⟨wf_empty .i64 13 Captured.body_13 hIdx hAdm hParams hLaw, ?_⟩
                              have hId : Captured.body_13.identity = "rust-path-v1::word64::is_empty" := by decide
                              unfold Spec.parse
                              rw [hId]
                              exact hLaw
                            | succ d14 =>
                              cases d14 with
                              | zero =>
                                have hIdx :
                                    Trusted.MirSemantics.getElem? Captured.program.bodies 14 =
                                      some Captured.body_14 := by rfl
                                rw [hIdx] at hGet
                                injection hGet with hEq
                                subst hEq
                                have hAdm : BodyStaticAdmitted Captured.program Captured.body_14 = true := by
                                  decide
                                have hParams :
                                    ((Captured.body_14.locals.drop 1).take Captured.body_14.argumentCount) =
                                      [.int .i64 false, .int .i64 false, .int .i64 false] := by rfl
                                have hLaw := full_at .i64 14 Captured.body_14 hIdx hAdm hParams run14
                                refine ⟨wf_full .i64 14 Captured.body_14 hIdx hAdm hParams hLaw, ?_⟩
                                have hId : Captured.body_14.identity = "rust-path-v1::word64::is_full" := by decide
                                unfold Spec.parse
                                rw [hId]
                                exact hLaw
                              | succ d15 =>
                                cases d15 with
                                | zero =>
                                  have hIdx :
                                      Trusted.MirSemantics.getElem? Captured.program.bodies 15 =
                                        some Captured.body_15 := by rfl
                                  rw [hIdx] at hGet
                                  injection hGet with hEq
                                  subst hEq
                                  have hAdm : BodyStaticAdmitted Captured.program Captured.body_15 = true := by
                                    decide
                                  have hParams :
                                      ((Captured.body_15.locals.drop 1).take Captured.body_15.argumentCount) =
                                        [.int .i64 false] := by rfl
                                  have hLaw := advance_at .i64 15 Captured.body_15 hIdx hAdm hParams run15 (Or.inr (Or.inr rfl))
                                  refine ⟨wf_advance .i64 15 Captured.body_15 hIdx hAdm hParams hLaw, ?_⟩
                                  have hId : Captured.body_15.identity = "rust-path-v1::word64::advance" := by decide
                                  unfold Spec.parse
                                  rw [hId]
                                  exact hLaw
                                | succ d16 =>
                                  cases d16 with
                                  | zero =>
                                    have hIdx :
                                        Trusted.MirSemantics.getElem? Captured.program.bodies 16 =
                                          some Captured.body_16 := by rfl
                                    rw [hIdx] at hGet
                                    injection hGet with hEq
                                    subst hEq
                                    have hAdm : BodyStaticAdmitted Captured.program Captured.body_16 = true := by
                                      decide
                                    have hParams :
                                        ((Captured.body_16.locals.drop 1).take Captured.body_16.argumentCount) =
                                          [.int .i64 false, .int .i64 false, .int .i64 false] := by rfl
                                    have hLaw := tail_at .i64 16 Captured.body_16 hIdx hAdm hParams run16 (Or.inr (Or.inr rfl))
                                    refine ⟨wf_tail .i64 16 Captured.body_16 hIdx hAdm hParams hLaw, ?_⟩
                                    have hId : Captured.body_16.identity = "rust-path-v1::word64::advance_tail" := by decide
                                    unfold Spec.parse
                                    rw [hId]
                                    exact hLaw
                                  | succ d17 =>
                                    cases d17 with
                                    | zero =>
                                      have hIdx :
                                          Trusted.MirSemantics.getElem? Captured.program.bodies 17 =
                                            some Captured.body_17 := by rfl
                                      rw [hIdx] at hGet
                                      injection hGet with hEq
                                      subst hEq
                                      have hAdm : BodyStaticAdmitted Captured.program Captured.body_17 = true := by
                                        decide
                                      have hParams :
                                          ((Captured.body_17.locals.drop 1).take Captured.body_17.argumentCount) =
                                            [.int .i64 false, .int .i64 false] := by rfl
                                      have hLaw := head_at .i64 17 Captured.body_17 hIdx hAdm hParams run17 (Or.inr (Or.inr rfl))
                                      refine ⟨wf_head .i64 17 Captured.body_17 hIdx hAdm hParams hLaw, ?_⟩
                                      have hId : Captured.body_17.identity = "rust-path-v1::word64::advance_head" := by decide
                                      unfold Spec.parse
                                      rw [hId]
                                      exact hLaw
                                    | succ d18 =>
                                      have hLen : Captured.program.bodies.length = 18 := by decide
                                      have hLe : Captured.program.bodies.length ≤ Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (d18)))))))))))))))))) := by
                                        rw [hLen]
                                        exact Nat.le_add_left 18 d18
                                      have hNone :=
                                        getElem?_none_of_length Captured.program.bodies
                                          (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ (Nat.succ d18))))))))))))))))))
                                          hLe
                                      rw [hNone] at hGet
                                      cases hGet

public theorem verify : Expected.claim := by
  unfold Expected.claim Trusted.MirSemantics.UnitTheorem
  refine ⟨?_, ?_⟩
  · rfl
  · unfold Trusted.MirSemantics.ProgramVerified
    refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
    · rfl
    · rfl
    · rfl
    · rfl
    · decide
    · intro defId body hGet
      exact (each defId body hGet).1
    · unfold Spec.specs Spec.holds
      intro defId body hGet
      exact (each defId body hGet).2

end Proof
