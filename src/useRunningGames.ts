import { useEffect, useState } from "react";
import { runningGames } from "./api";
import type { RunningGame } from "./types";

const POLL_INTERVAL_MS = 3000;
const EMPTY: ReadonlyMap<string, number> = new Map();

function sameGames(previous: ReadonlyMap<string, number>, games: RunningGame[]): boolean {
  return (
    previous.size === games.length && games.every((game) => previous.get(game.id) === game.startedAt * 1000)
  );
}

export function useRunningGames(): ReadonlyMap<string, number> {
  const [runningSince, setRunningSince] = useState<ReadonlyMap<string, number>>(EMPTY);

  useEffect(() => {
    let cancelled = false;
    async function refresh() {
      try {
        const games = await runningGames();
        if (cancelled) return;
        setRunningSince((previous) =>
          sameGames(previous, games)
            ? previous
            : new Map(games.map((game) => [game.id, game.startedAt * 1000])),
        );
      } catch {
        if (!cancelled) setRunningSince(EMPTY);
      }
    }
    void refresh();
    const interval = window.setInterval(() => void refresh(), POLL_INTERVAL_MS);
    return () => {
      cancelled = true;
      window.clearInterval(interval);
    };
  }, []);

  return runningSince;
}
