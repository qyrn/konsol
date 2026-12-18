import { useEffect, useState } from "react";
import { errorMessage, getAchievements } from "../api";
import { rarityLabel } from "../format";
import { MILESTONE_HOURS, milestoneTitle } from "../milestones";
import { cssVariable } from "../images";
import type { Achievement, Game } from "../types";
import { CloseButton } from "./CloseButton";
import { CoverImage } from "./CoverImage";
import { Modal } from "./Modal";

interface AchievementsPanelProps {
  game: Game;
  refreshKey: number;
  onClose: () => void;
}

type AchievementFilter = "all" | "unlocked" | "locked";

const FILTER_LABELS: Record<AchievementFilter, string> = {
  all: "Tous",
  unlocked: "Débloqués",
  locked: "À débloquer",
};

const dateFormatter = new Intl.DateTimeFormat("fr-FR", { day: "numeric", month: "short", year: "numeric" });

function unlockLabel(achievement: Achievement): string {
  if (achievement.unlocked) return "Débloqué";
  return achievement.untracked ? "Pas suivi" : "Verrouillé";
}

function matchesFilter(achievement: Achievement, filter: AchievementFilter): boolean {
  if (filter === "all") return true;
  return achievement.unlocked === (filter === "unlocked");
}

export function AchievementsPanel({ game, refreshKey, onClose }: AchievementsPanelProps) {
  const [achievements, setAchievements] = useState<Achievement[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<AchievementFilter>("all");

  useEffect(() => {
    let cancelled = false;
    getAchievements(game.id)
      .then((list) => {
        if (!cancelled) setAchievements(list);
      })
      .catch((loadError: unknown) => {
        if (!cancelled) setError(errorMessage(loadError));
      });
    return () => {
      cancelled = true;
    };
  }, [game.id, refreshKey]);

  const list = achievements ?? [];
  const showMilestones = !game.achievements && (error !== null || achievements?.length === 0);
  const reachedMilestones = MILESTONE_HOURS.filter(
    (hours) => (game.details.playtimeMinutes ?? 0) >= hours * 60,
  ).length;
  const unlockedCount = showMilestones
    ? reachedMilestones
    : list.filter((achievement) => achievement.unlocked).length;
  const total = showMilestones
    ? MILESTONE_HOURS.length
    : (game.achievements?.total ?? (achievements && achievements.length > 0 ? achievements.length : null));
  const progress = total ? Math.round((unlockedCount / total) * 100) : null;
  const counts: Record<AchievementFilter, number> = {
    all: list.length,
    unlocked: unlockedCount,
    locked: list.length - unlockedCount,
  };
  const shown = list.filter((achievement) => matchesFilter(achievement, filter));

  return (
    <Modal labelledBy="achievements-title" className="achievements-panel" onClose={onClose}>
      <header className="achievements-header">
        <span className="achievements-thumb">
          <CoverImage game={game} />
        </span>
        <div className="achievements-heading">
          <p className="overline">Succès</p>
          <h2 id="achievements-title">{game.title}</h2>
        </div>
        <div className="achievements-score">
          <p className="achievements-count">{total ? `${unlockedCount} / ${total}` : unlockedCount}</p>
          <p>{progress !== null ? `${progress} % débloqués` : "débloqués"}</p>
        </div>
        <CloseButton onClose={onClose} />
      </header>
      {progress !== null && (
        <span className="progress-track" aria-hidden="true">
          <span className="progress-fill" style={cssVariable("--progress", `${progress}%`)} />
        </span>
      )}
      <div className="filter-pills" role="group" aria-label="Filtrer les succès" hidden={showMilestones}>
        {(Object.keys(FILTER_LABELS) as AchievementFilter[]).map((key) => (
          <button
            key={key}
            type="button"
            className="filter-pill"
            aria-pressed={filter === key}
            onClick={() => setFilter(key)}
          >
            {FILTER_LABELS[key]}
            <span>{counts[key]}</span>
          </button>
        ))}
      </div>
      {game.source === "gog" && (
        <p className="panel-note">
          Les succès GOG viennent du cache de Heroic, ils se mettent à jour quand Heroic se synchronise.
        </p>
      )}
      {error && !showMilestones && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
      {showMilestones && (
        <>
          <p className="panel-note">
            Ce jeu a pas de succès, du coup Konsol t'en donne : un palier à chaque cap de temps de jeu, avec
            une notification quand tu l'atteins.
          </p>
          <ul className="achievement-list">
            {MILESTONE_HOURS.map((hours) => {
              const reached = (game.details.playtimeMinutes ?? 0) >= hours * 60;
              return (
                <li key={hours} className="achievement" data-unlocked={reached}>
                  <span className="achievement-icon achievement-icon-empty">{reached ? "✓" : ""}</span>
                  <span className="achievement-text">
                    <span className="achievement-name">{milestoneTitle(hours)}</span>
                    <span className="achievement-description">Jouer {hours} h au total.</span>
                  </span>
                  <span className="achievement-date">{reached ? "Débloqué" : "Verrouillé"}</span>
                </li>
              );
            })}
          </ul>
        </>
      )}
      <ul className="achievement-list">
        {shown.map((achievement) => (
          <li
            key={achievement.id}
            className="achievement"
            data-unlocked={achievement.unlocked}
            data-untracked={achievement.untracked}
          >
            {achievement.iconUrl ? (
              <img className="achievement-icon" src={achievement.iconUrl} alt="" loading="lazy" />
            ) : (
              <span className="achievement-icon achievement-icon-empty">{achievement.unlocked && "✓"}</span>
            )}
            <span className="achievement-text">
              <span className="achievement-name">{achievement.name}</span>
              {achievement.description && (
                <span className="achievement-description">{achievement.description}</span>
              )}
            </span>
            <span className="achievement-meta">
              {achievement.unlockedAt !== null ? (
                <time
                  className="achievement-date"
                  dateTime={new Date(achievement.unlockedAt * 1000).toISOString()}
                >
                  {dateFormatter.format(new Date(achievement.unlockedAt * 1000))}
                </time>
              ) : (
                <span className="achievement-date">{unlockLabel(achievement)}</span>
              )}
              {rarityLabel(achievement.rarityTenths) && (
                <span className="achievement-rarity">{rarityLabel(achievement.rarityTenths)}</span>
              )}
            </span>
          </li>
        ))}
      </ul>
    </Modal>
  );
}
