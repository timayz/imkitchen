import { useEffect, useState } from '@lynx-js/react';

import dishesIcon from '../../assets/icons/dishes.png';
import groceriesIcon from '../../assets/icons/groceries.png';
import listIcon from '../../assets/icons/list.png';
import recipesIcon from '../../assets/icons/recipes.png';
import settingsIcon from '../../assets/icons/settings.png';
import { refreshSession } from '../../lib/api/auth.js';
import { isOffline, onOfflineChange } from '../../lib/api/reachability.js';
import { sendChecks } from '../../lib/groceries.js';
import { t } from '../../lib/i18n/index.js';
import { useShown } from '../../lib/lifecycle.js';
import { pageParams } from '../../lib/nav.js';
import { type Session, loadSession, onSessionChange, reloadSession } from '../../lib/session.js';
import { sendWrites, startSending } from '../../lib/writes.js';
import { BottomTabs, type Tab } from '../../ui/BottomTabs.js';
import { OfflineBanner } from '../../ui/OfflineBanner.js';
import { Screen } from '../../ui/Screen.js';
import { Auth } from './Auth.js';
import { Cooking } from './Cooking.js';
import { Dishes } from './Dishes.js';
import { Groceries } from './Groceries.js';
import { List } from './List.js';
import { Recipes } from './Recipes.js';
import { Settings } from './Settings.js';
import { Tutorial } from './Tutorial.js';
import { Waiting } from './Waiting.js';
import './App.css';

// The screens, in the order the web application's navigation gives them.
const TABS = ['recipes', 'dishes', 'list', 'groceries', 'settings'] as const;

export type TabKey = (typeof TABS)[number];

const ICONS: Record<TabKey, string> = {
  recipes: recipesIcon,
  dishes: dishesIcon,
  list: listIcon,
  groceries: groceriesIcon,
  settings: settingsIcon,
};

function initialTab(): TabKey {
  const tab = pageParams().tab as TabKey | undefined;
  return tab && TABS.includes(tab) ? tab : 'recipes';
}

/** How long the api is left alone before it is asked again, while offline. */
const RETRY_MS = 30_000;

/**
 * The app: the sign-in form for whoever is not signed in, the shell for who
 * is. The session is the one kept on the device, so a user stays signed in
 * from one start of the app to the next; the api is then asked whether it
 * still stands, and an api that cannot be reached leaves the user in.
 *
 * The app is read in the language the user chose in their settings, which
 * the session keeps (`refreshSession`): every screen renders again when it
 * changes, here or on another device.
 */
export function App() {
  // `undefined` until the device said whether it keeps a session.
  const [session, setSession] = useState<Session | null | undefined>(undefined);

  useEffect(() => {
    const stop = onSessionChange(setSession);
    void loadSession().then(setSession);
    return stop;
  }, []);

  // A session kept from the last start, or just opened: the api is asked
  // whether it stands, and what language its user chose to read.
  const token = session?.token;
  useEffect(() => {
    if (token !== undefined) void refreshSession();
  }, [token]);

  // Back in front: a screen pushed on top of this one may have been signed
  // out by the api, and the session may have ended while the app was away.
  useShown(() => {
    void reloadSession().then((kept) => {
      if (kept) void refreshSession();
    });
  });

  // The container is the colour of the page: nothing flashes meanwhile.
  if (session === undefined) return <Screen />;
  if (session === null) return <Auth />;
  return <Shell session={session} />;
}

/**
 * The shell: one native container hosting the tabs, each a screen of its
 * own feature. Screens opened from a tab are separate bundles, pushed on top.
 * Above every tab, the step of the tutorial the user is at, and the recipes
 * being cooked, to come back to.
 *
 * Whatever the tab, what was done without a connection is sent once the
 * api answers again: the commands that wait (`lib/writes.ts`), then the
 * groceries that were checked (`lib/groceries.ts`). It is asked from time
 * to time while it does not, and what waits is said above the tabs.
 */
function Shell({ session }: { session: Session }) {
  const [tab, setTab] = useState<TabKey>(initialTab);
  const [offline, setOffline] = useState(isOffline);

  useEffect(() => onOfflineChange(setOffline), []);

  // This bundle is the one that sends the commands that wait.
  useEffect(startSending, []);

  /** Tells the api what waits: the commands first, the list may change. */
  const send = () => {
    void sendWrites().then(() => {
      // The groceries tab tells the api itself, and shows what it answers.
      if (tab !== 'groceries' || offline) void sendChecks();
    });
  };

  useEffect(() => {
    if (offline) {
      const timer = setInterval(send, RETRY_MS);
      return () => clearInterval(timer);
    }
    send();
  }, [offline, tab]);

  // Back in front: the connection may have come back while the app was
  // away, and a screen pushed on top may have left something to send.
  useShown(send);

  // The tutorial started over is at the top of the page: so is the user.
  const toTop = () => {
    try {
      lynx
        .createSelectorQuery()
        .select('#shell-scroll')
        .invoke({ method: 'scrollTo', params: { offset: 0, smooth: true } })
        .exec();
    } catch {
      // A host without the method: the tutorial is a scroll away.
    }
  };

  const tabs: Tab<TabKey>[] = TABS.map((key) => ({
    key,
    label: t(`tabs.${key}`),
    icon: ICONS[key],
  }));

  return (
    <Screen>
      {offline && <OfflineBanner onRetry={() => void refreshSession()} />}
      <view className="shell__body">
        <scroll-view id="shell-scroll" className="shell__scroll" scroll-orientation="vertical">
          <view className="content">
            <Tutorial tab={tab} onTab={setTab} />
            <Cooking />
            <Waiting />
            <text className="h1">{t(`tabs.${tab}`)}</text>
            {tab === 'settings' ? (
              <Settings session={session} onTutorialRestart={toTop} />
            ) : tab === 'recipes' ? (
              <Recipes />
            ) : tab === 'dishes' ? (
              <Dishes />
            ) : tab === 'list' ? (
              <List />
            ) : (
              <Groceries />
            )}
          </view>
        </scroll-view>
      </view>
      <BottomTabs tabs={tabs} active={tab} onSelect={setTab} />
    </Screen>
  );
}
