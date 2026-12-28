// What happens once a game's files are installed. The install is already done by then, so the
// library must list the game even when the person keeps the edits that opening it would drop.
import { gameName, gameOf } from "./GameLibrary";

type Steps = {
  /** Rereads the installed games without touching the open setup. */
  refresh: () => Promise<void>;
  /** Asks before unapplied edits are lost; true at once when there are none. */
  agrees: (what: string) => Promise<boolean>;
  open: (name: string) => Promise<void>;
  notify: (text: string) => void;
};
export async function openInstalled(name: string, { refresh, agrees, open, notify }: Steps) {
  await refresh();
  const game = gameName(gameOf(name));
  if (await agrees(`${game} is installed. Opening it now`)) await open(name);
  else notify(`${game} is installed. Open it from Library when you're ready.`);
}
