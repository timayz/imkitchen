import { useEffect, useState } from '@lynx-js/react';

import dishesIcon from '../../assets/icons/dishes.png';
import groceriesIcon from '../../assets/icons/groceries.png';
import listIcon from '../../assets/icons/list.png';
import recipesIcon from '../../assets/icons/recipes.png';
import settingsIcon from '../../assets/icons/settings.png';
import { refreshSession, signOut } from '../../lib/api/auth.js';
import { isOffline, onOfflineChange } from '../../lib/api/reachability.js';
import { type MessageKey, t } from '../../lib/i18n/index.js';
import { pageParams, push } from '../../lib/nav.js';
import { type Session, loadSession, onSessionChange, reloadSession } from '../../lib/session.js';
import { BottomTabs, type Tab } from '../../ui/BottomTabs.js';
import { OfflineBanner } from '../../ui/OfflineBanner.js';
import { Screen } from '../../ui/Screen.js';
import { Auth } from './Auth.js';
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

/**
 * The app: the sign-in form for whoever is not signed in, the shell for who
 * is. The session is the one kept on the device, so a user stays signed in
 * from one start of the app to the next; the api is then asked whether it
 * still stands, and an api that cannot be reached leaves the user in.
 */
export function App() {
  // `undefined` until the device said whether it keeps a session.
  const [session, setSession] = useState<Session | null | undefined>(undefined);

  useEffect(() => {
    const stop = onSessionChange(setSession);
    void loadSession().then((kept) => {
      setSession(kept);
      if (kept) void refreshSession();
    });
    return stop;
  }, []);

  // Back in front: a screen pushed on top of this one may have been signed
  // out by the api, and the session may have ended while the app was away.
  useEffect(() => {
    const emitter = lynx.getJSModule?.('GlobalEventEmitter');
    if (!emitter) return;
    const onShow = () => {
      void reloadSession().then((kept) => {
        if (kept) void refreshSession();
      });
    };
    emitter.addListener('onShow', onShow);
    emitter.addListener('onEnterForeground', onShow);
    return () => {
      emitter.removeListener('onShow', onShow);
      emitter.removeListener('onEnterForeground', onShow);
    };
  }, []);

  // The container is the colour of the page: nothing flashes meanwhile.
  if (session === undefined) return <Screen />;
  if (session === null) return <Auth />;
  return <Shell session={session} />;
}

/**
 * The shell: one native container hosting the tabs, each a screen of its
 * own feature. Screens opened from a tab are separate bundles, pushed on top.
 */
function Shell({ session }: { session: Session }) {
  const [tab, setTab] = useState<TabKey>(initialTab);
  const [offline, setOffline] = useState(isOffline);

  useEffect(() => onOfflineChange(setOffline), []);

  const tabs: Tab<TabKey>[] = TABS.map((key) => ({
    key,
    label: t(`tabs.${key}`),
    icon: ICONS[key],
  }));

  return (
    <Screen>
      {offline && <OfflineBanner onRetry={() => void refreshSession()} />}
      <view className="shell__body">
        <scroll-view className="shell__scroll" scroll-orientation="vertical">
          <view className="content">
            <text className="h1">{t(`tabs.${tab}`)}</text>
            {tab === 'settings' ? (
              <Settings session={session} />
            ) : (
              <Empty message={`${tab}.empty`} />
            )}
          </view>
        </scroll-view>
      </view>
      <BottomTabs tabs={tabs} active={tab} onSelect={setTab} />
    </Screen>
  );
}

/** What a tab shows until its feature is built. */
function Empty({ message }: { message: MessageKey }) {
  return <text className="muted">{t(message)}</text>;
}

function Settings({ session }: { session: Session }) {
  const [leaving, setLeaving] = useState(false);

  const leave = () => {
    if (leaving) return;
    setLeaving(true);
    // The sign-in form takes the place of the shell once the session is gone.
    void signOut().catch(() => setLeaving(false));
  };

  return (
    <>
      <view className="card">
        <view className="row settings__account">
          <text className="body">{t('settings.account')}</text>
          <text id="settings-email" className="muted">
            {t('settings.account.email', { email: session.user.email })}
          </text>
        </view>
        <view
          id="settings-sign-out"
          className="row row--divided"
          accessibility-element={true}
          accessibility-label={t('settings.sign_out')}
          accessibility-traits="button"
          bindtap={leave}
        >
          <text className="settings__sign-out">{t('settings.sign_out')}</text>
        </view>
      </view>
      <view className="card">
        <view
          id="settings-about"
          className="row"
          accessibility-element={true}
          accessibility-label={t('settings.about')}
          accessibility-traits="button"
          bindtap={() => void push('about')}
        >
          <text className="body">{t('settings.about')}</text>
          <text className="muted">›</text>
        </view>
      </view>
    </>
  );
}
