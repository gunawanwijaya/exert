// @ts-check
import { cardValue, pickBasicStrategy, scoreHand } from "./engine.js";

/**
 * Count remaining cards by rank value (index 1 = Ace, 2..9 = pips, 10 = T/J/Q/K)
 * strictly from public visible cards on the table (never reads hidden hole card or deck).
 * @param {string[]} visibleCards
 */
function buildRemainingCounts(visibleCards) {
  const counts = [0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 16];
  let total = 52;
  for (const c of visibleCards) {
    if (!c || c === "??") continue;
    const v = cardValue(c);
    const idx = v === 11 ? 1 : v;
    if (idx >= 1 && idx <= 10 && counts[idx] > 0) {
      counts[idx] -= 1;
      total -= 1;
    }
  }
  return { counts, total: Math.max(1, total) };
}

/**
 * Compute exact dealer final outcome probabilities starting from (total, soft)
 * using current public unseen rank proportions (memoized DP, < 0.1ms).
 * @param {number} startTotal
 * @param {boolean} startSoft
 * @param {boolean} isH17
 * @param {number[]} counts
 * @param {number} totalRem
 */
function dealerFinishDist(startTotal, startSoft, isH17, counts, totalRem) {
  /** @type {Map<number, number[]>} */
  const memo = new Map();
  const invTotal = 1 / Math.max(1, totalRem);

  /** @param {number} tot @param {boolean} soft @returns {number[]} [17,18,19,20,21,bust] */
  const solve = (tot, soft) => {
    if (tot > 21) return [0, 0, 0, 0, 0, 1];
    if (tot > 17 || (tot === 17 && !(isH17 && soft))) {
      const out = [0, 0, 0, 0, 0, 0];
      out[tot - 17] = 1;
      return out;
    }
    const key = tot * 2 + (soft ? 1 : 0);
    const hit = memo.get(key);
    if (hit) return hit;

    const acc = [0, 0, 0, 0, 0, 0];
    for (let r = 1; r <= 10; r += 1) {
      const cnt = counts[r];
      if (cnt <= 0) continue;
      const p = cnt * invTotal;
      let nt = tot + (r === 1 ? 11 : r);
      let ns = soft || r === 1;
      if (nt > 21 && ns) {
        nt -= 10;
        ns = false;
      }
      const sub = solve(nt, ns);
      for (let k = 0; k < 6; k += 1) acc[k] += p * sub[k];
    }
    memo.set(key, acc);
    return acc;
  };

  return solve(startTotal, startSoft);
}

/**
 * Compute strictly public-information Stand Win/Push/Lose probabilities & Bust-on-Hit %.
 * @param {{
 *   state: string,
 *   dealerUpcard: string | null,
 *   dealerCards: string[],
 *   playerHands: Array<{ cards: string[], fromSplit?: boolean, owner?: "human" | "ai" }>,
 *   activeHandIdx: number,
 *   activeOverlays: string[],
 * }} snap
 */
export function computePublicOdds(snap) {
  if (snap.state !== "player_turn") return null;
  const active = snap.playerHands[snap.activeHandIdx];
  const hand =
    active?.owner === "human" ? active : snap.playerHands.find((h) => h.owner === "human");
  if (!hand || !snap.dealerUpcard || hand.cards.length === 0) return null;

  const pScore = scoreHand(hand.cards);
  const isH17 = snap.activeOverlays.includes("downtown-h17");
  const usPeek = !snap.activeOverlays.includes("euro-no-hole") && snap.state === "player_turn";

  /** @type {string[]} */
  const visible = [
    ...snap.dealerCards.filter((c) => c !== "??"),
    ...snap.playerHands.flatMap((h) => h.cards),
  ];
  const { counts, total } = buildRemainingCounts(visible);

  // Exact single-card Bust-on-Hit probability
  let bustCards = 0;
  for (let r = 1; r <= 10; r += 1) {
    const cnt = counts[r];
    if (cnt <= 0) continue;
    let nt = pScore.total + (r === 1 ? 11 : r);
    let ns = pScore.soft || r === 1;
    if (nt > 21 && ns) {
      nt -= 10;
      ns = false;
    }
    if (nt > 21) bustCards += cnt;
  }
  const hitBustPct = Math.round((bustCards / total) * 100);

  if (pScore.total > 21) {
    return { standWinPct: 0, standPushPct: 0, standLosePct: 100, hitBustPct: 100 };
  }

  // Condition hole card over public unseen deck (excluding ruled-out US peek naturals)
  const upVal = cardValue(snap.dealerUpcard);
  const upIsAce = upVal === 11;
  let holeWeightSum = 0;
  for (let r = 1; r <= 10; r += 1) {
    if (usPeek && ((upIsAce && r === 10) || (upVal === 10 && r === 1))) continue;
    holeWeightSum += counts[r];
  }
  if (holeWeightSum <= 0) holeWeightSum = total;

  let win = 0;
  let push = 0;

  for (let r = 1; r <= 10; r += 1) {
    const cnt = counts[r];
    if (cnt <= 0) continue;
    if (usPeek && ((upIsAce && r === 10) || (upVal === 10 && r === 1))) continue;
    const pHole = cnt / holeWeightSum;
    const isDealerBj = (upIsAce && r === 10) || (upVal === 10 && r === 1);
    if (isDealerBj) {
      const pNat = !hand.fromSplit && hand.cards.length === 2 && pScore.total === 21;
      if (pNat) push += pHole;
      continue;
    }

    let dt = upVal + (r === 1 ? 11 : r);
    let ds = upIsAce || r === 1;
    if (dt > 21 && ds) {
      dt -= 10;
      ds = false;
    }

    const nextCounts = [...counts];
    nextCounts[r] = Math.max(0, nextCounts[r] - 1);
    const dist = dealerFinishDist(dt, ds, isH17, nextCounts, Math.max(1, total - 1));

    // dist indices: 0->17, 1->18, 2->19, 3->20, 4->21, 5->bust
    win += pHole * dist[5];
    for (let k = 0; k < 5; k += 1) {
      const dTot = 17 + k;
      if (pScore.total > dTot) win += pHole * dist[k];
      else if (pScore.total === dTot) push += pHole * dist[k];
    }
  }

  const standWinPct = Math.round(win * 100);
  const standPushPct = Math.round(push * 100);
  const standLosePct = Math.max(0, 100 - standWinPct - standPushPct);

  return { standWinPct, standPushPct, standLosePct, hitBustPct };
}

const MOVE_TITLE = /** @type {Record<string, string>} */ ({
  hit: "Hit",
  stand: "Stay",
  double: "2X Double",
  split: "Split",
  surrender: "Fold",
  decline_insurance: "Pass",
  buy_insurance: "Insure",
  deal: "Deal Hand",
  new_hand: "New Hand",
});

/**
 * Derive a live FoW-safe Basic-Strategy hint that automatically adapts to active rule overlays.
 * @param {any} snap
 * @param {ReturnType<typeof computePublicOdds>} odds
 */
export function computeStrategyHint(snap, odds) {
  if (!snap || snap.loadError || snap.activeIsAi) return null;
  if (snap.state === "insurance_offer") {
    return {
      event: "decline_insurance",
      label: "Decline Insurance",
      reason: "2:1 Insurance carries a ~7.4% house edge unless deck is ten-rich.",
    };
  }
  if (snap.state !== "player_turn") return null;

  const move = pickBasicStrategy(snap, "basic");
  if (!move) return null;

  const hand = snap.playerHands[snap.activeHandIdx];
  const sc = hand ? scoreHand(hand.cards) : { total: 0, soft: false };
  const up = snap.dealerUpcard ? (snap.dealerUpcard[0] === "T" ? "10" : snap.dealerUpcard[0]) : "?";
  const handDesc = `${sc.soft ? "Soft" : "Hard"} ${sc.total}`;
  const label = MOVE_TITLE[move] ?? move;

  let reason = `${handDesc} vs Dealer ${up}`;
  if (move === "stand" && odds) {
    reason = `${handDesc} vs ${up} · Standing wins ${odds.standWinPct}% (push ${odds.standPushPct}%)`;
  } else if (move === "hit" && odds) {
    reason = `${handDesc} vs ${up} · Only ${odds.hitBustPct}% bust risk on hit`;
  } else if (move === "double") {
    reason = `${handDesc} vs weak Dealer ${up} · Double captures +EV`;
  } else if (move === "split") {
    reason = `Split pair vs Dealer ${up} for stronger two-hand EV`;
  } else if (move === "surrender") {
    reason = `${handDesc} vs strong ${up} · Recover 50% wager to cut expected loss`;
  }

  return { event: move, label, reason };
}
