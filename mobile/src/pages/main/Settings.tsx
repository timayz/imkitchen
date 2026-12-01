import { useEffect, useRef, useState } from '@lynx-js/react';

import {
  type Device,
  changePassword,
  deleteAccount,
  getDevices,
  signOut,
  signOutDevice,
  signOutEverywhereElse,
  updateProfile,
} from '../../lib/api/auth.js';
import { errorMessage, fieldMessage } from '../../lib/api/client.js';
import {
  SOURCES,
  type Settings as Standing,
  type Sources,
  keepLanguage,
} from '../../lib/api/settings.js';
import { LOCALES, type Locale, type MessageKey, spoken, t } from '../../lib/i18n/index.js';
import { STALE_MS, useFront } from '../../lib/lifecycle.js';
import { push } from '../../lib/nav.js';
import { keepRead, keptRead } from '../../lib/reads.js';
import { whole } from '../../lib/recipe-form.js';
import type { Session } from '../../lib/session.js';
import { currentStep, restart, skip, stepNumber, useTutorial } from '../../lib/tutorial.js';
import { helpUrl, readPage } from '../../lib/web-page.js';
import { keptSettings, readSettings, say } from '../../lib/writes.js';
import { Button } from '../../ui/Button.js';
import { TextField } from '../../ui/TextField.js';
import { TabPage, type TabProps } from './tab.js';
import './Settings.css';

/** A part of the settings: what one command of the api sets. */
type Part =
  'list' | 'language' | 'tutorial' | 'name' | 'password' | 'device' | 'sessions' | 'deletion';

/** What a device is shown as: what it named itself, when the api knows it. */
function deviceName(device: Device): string {
  const named = [device.app, device.system].filter(Boolean).join(' · ');
  return named || t('settings.device.unknown');
}

/** When a device was last used, which the api knows to the day. */
function lastUsed(device: Device): string {
  const days = Math.max(0, Math.floor((Date.now() / 1000 - device.last_used_at) / 86_400));
  if (days === 0) return t('settings.device.used.zero');
  return t(days === 1 ? 'settings.device.used.one' : 'settings.device.used.other', { count: days });
}

/** The languages to choose among: the one of the device first. */
const LANGUAGES: (Locale | null)[] = [null, ...(Object.keys(LOCALES) as Locale[])];

/**
 * The settings of the user and their account: how their list is generated,
 * the language they read, the tutorial, the name the account shows, its
 * password, the devices it is signed in on, and deleting it.
 *
 * Each part is set on its own, as a whole, by a command of the api's: what
 * is set here is set on every device the user signs in on, and what the api
 * refuses is said in the part it was asked of. The settings are read from
 * the api each time the tab is opened, and so are the devices; the account
 * is who the session signs in. The tutorial is the one the shell shows above the tabs
 * (`lib/tutorial.ts`): it is skipped and started over from here.
 *
 * The settings and the devices are kept on the device as the api last said
 * them (`lib/reads.ts`): shown at once, then as the api says them, and
 * alone when it cannot be reached. How the list is generated, the language
 * and the tutorial are set without a connection too: here at once, and at
 * the api later (`lib/writes.ts`). The account takes the api.
 */
export function Settings({
  session,
  onTutorialRestart,
  active = true,
  above,
}: TabProps & {
  session: Session;
  /** The tutorial was started over: it is shown again, above the tabs. */
  onTutorialRestart?: () => void;
}) {
  // `null` until the api answered.
  const [standing, setStanding] = useState<Standing | null>(null);
  const [unread, setUnread] = useState<unknown>(null);
  // The fields keep their own text; the forms hold it as it is typed.
  const servings = useRef('');
  const meals = useRef('');
  const [sources, setSources] = useState<Sources>(SOURCES[0]);
  // The fields of the list start again when the api says other numbers
  // than the device kept, unless the user is already changing them.
  const [listTurn, setListTurn] = useState(0);
  const changing = useRef(false);
  const name = useRef(session.user.name);
  const currentPassword = useRef('');
  const password = useRef('');
  // The fields of the password are emptied once it is changed: new ones.
  const [passwordTurn, setPasswordTurn] = useState(0);
  const deletionPassword = useRef('');
  // `null` until the api said them: the tab does without when it cannot.
  const [devices, setDevices] = useState<Device[] | null>(null);
  // `null` until the api said where the user is.
  const tutorial = useTutorial();

  // The part being set, the one that was just set, and the one refused.
  const [busy, setBusy] = useState<Part | 'leaving' | null>(null);
  // Told apart from `busy`, which only changes with the next render.
  const running = useRef(false);
  const [done, setDone] = useState<Part | null>(null);
  // Whether what was just set waits for the api to be told.
  const [kept, setKept] = useState(false);
  const [failure, setFailure] = useState<{ part: Part; err: unknown } | null>(null);

  const show = (read: Standing) => {
    if (!changing.current) {
      servings.current = String(read.list.servings);
      meals.current = String(read.list.meals);
      setSources(read.list.sources);
      setListTurn((turn) => turn + 1);
    }
    setStanding(read);
  };

  // When the api was last asked.
  const readAt = useRef(0);

  const load = () => {
    readAt.current = Date.now();
    setUnread(null);
    readSettings().then(
      (read) => {
        show(read);
        // Set on another device since the app started.
        void keepLanguage(spoken(read.language)).catch(() => {});
      },
      (err: unknown) => setUnread(err)
    );
    getDevices().then(
      (listed) => {
        setDevices(listed);
        void keepRead('devices', listed);
      },
      () => {}
    );
  };

  // `false` until the settings were shown, as the device or the api says.
  const shown = useRef(false);
  shown.current = standing !== null;

  useEffect(() => {
    // What the device keeps is shown at once, until the api answers.
    void keptSettings().then((read) => {
      if (read && !shown.current) show(read);
    });
    void keptRead<Device[]>('devices').then((listed) => {
      if (Array.isArray(listed)) setDevices((now) => now ?? listed);
    });
    load();
  }, []);

  // In front again long after they were read: another device may have set
  // them, or signed in.
  useFront(active, () => {
    if (Date.now() - readAt.current > STALE_MS) load();
  });

  /**
   * Sets `part` with `command`, and says how it went in the part: `waiting`
   * when the api is told later.
   */
  const set = async (part: Part, command: () => Promise<void | 'sent' | 'waiting'>) => {
    if (running.current) return;
    running.current = true;
    setBusy(part);
    setDone(null);
    setFailure(null);
    try {
      setKept((await command()) === 'waiting');
      setDone(part);
    } catch (err) {
      setFailure({ part, err });
    }
    running.current = false;
    setBusy(null);
  };

  const saveList = () =>
    set('list', () =>
      say({
        kind: 'settings.list',
        body: { servings: whole(servings.current), meals: whole(meals.current), sources },
      })
    );

  const speakIn = (language: Locale | null) =>
    set('language', async () => {
      const how = await say({ kind: 'settings.language', language });
      // Told later, the app is read in it from now all the same.
      if (how === 'waiting') await keepLanguage(language ?? undefined).catch(() => {});
      return how;
    });

  const savePassword = () =>
    set('password', async () => {
      await changePassword(currentPassword.current, password.current);
      currentPassword.current = '';
      password.current = '';
      setPasswordTurn((turn) => turn + 1);
    });

  const endDevice = (device: Device) =>
    set('device', async () => {
      await signOutDevice(device.id);
      setDevices((listed) => listed?.filter((one) => one.id !== device.id) ?? null);
    });

  const endOthers = () =>
    set('sessions', async () => {
      await signOutEverywhereElse();
      setDevices((listed) => listed?.filter((one) => one.current) ?? null);
    });

  // The sign-in form takes the place of the shell once the account is gone.
  const erase = () => set('deletion', () => deleteAccount(deletionPassword.current));

  const leave = () => {
    if (running.current) return;
    running.current = true;
    setBusy('leaving');
    // The sign-in form takes the place of the shell once the session is gone.
    void signOut().catch(() => {
      running.current = false;
      setBusy(null);
    });
  };

  const refused = (part: Part) => (failure?.part === part ? failure.err : null);
  /**
   * What is said of `part`, refused or set: under what was tapped, which
   * stays where it is.
   */
  const said = (part: Part, message: MessageKey = 'settings.saved') => {
    const err = refused(part);
    if (err !== null) {
      return (
        <text id={`settings-${part}-error`} className="notice notice--error">
          {errorMessage(err)}
        </text>
      );
    }
    if (done === part) {
      return (
        <text id={`settings-${part}-done`} className="notice notice--done">
          {t(kept ? 'writes.kept' : message)}
        </text>
      );
    }
    return null;
  };

  const listRefused = fieldMessage(refused('list'), 'sources');

  const step = tutorial ? currentStep(tutorial) : undefined;
  // What there is to start over: a step done, or a tutorial skipped.
  const begun =
    tutorial !== null && (tutorial.skipped || tutorial.steps.some((one) => one.completed));
  const tutorialError = refused('tutorial');

  return (
    <TabPage id="settings-scroll" above={above}>
      <text className="h2 settings__first">{t('settings.list')}</text>
      <text className="muted">{t('settings.list.hint')}</text>
      {unread !== null && (
        <>
          <text id="settings-unread" className="notice notice--error">
            {errorMessage(unread)}
          </text>
          <Button id="settings-retry" kind="quiet" label={t('common.retry')} onTap={load} />
        </>
      )}
      {standing !== null && (
        <>
          <TextField
            key={`servings-${listTurn}`}
            id="settings-servings"
            label={t('settings.servings')}
            type="number"
            value={servings.current}
            onChange={(value) => {
              changing.current = true;
              servings.current = value;
            }}
            maxlength={4}
            error={fieldMessage(refused('list'), 'servings')}
          />
          <TextField
            key={`meals-${listTurn}`}
            id="settings-meals"
            label={t('settings.meals')}
            type="number"
            value={meals.current}
            onChange={(value) => {
              changing.current = true;
              meals.current = value;
            }}
            maxlength={2}
            error={fieldMessage(refused('list'), 'meals')}
          />
          <text className="field__label">{t('settings.sources')}</text>
          <view className="card">
            {SOURCES.map((word, index) => (
              <Choice
                key={word}
                id={`settings-sources-${word}`}
                label={t(`settings.sources.${word}`)}
                chosen={sources === word}
                first={index === 0}
                onTap={() => {
                  changing.current = true;
                  setSources(word);
                }}
              />
            ))}
          </view>
          {listRefused !== undefined && <text className="field__error">{listRefused}</text>}
          <Button
            id="settings-list-save"
            label={t(busy === 'list' ? 'settings.saving' : 'settings.save')}
            onTap={() => void saveList()}
            disabled={busy !== null}
          />
        </>
      )}
      {said('list')}

      <text className="h2">{t('settings.language')}</text>
      <text className="muted">{t('settings.language.hint')}</text>
      <view className="card">
        {LANGUAGES.map((language, index) => (
          <Choice
            key={language ?? 'device'}
            id={`settings-language-${language ?? 'device'}`}
            label={language ? LOCALES[language] : t('settings.language.device')}
            chosen={(session.language ?? null) === language}
            first={index === 0}
            onTap={() => void speakIn(language)}
          />
        ))}
      </view>
      {said('language')}

      {tutorial !== null && (
        <>
          <text className="h2">{t('settings.tutorial')}</text>
          <text id="settings-tutorial-state" className="muted">
            {step !== undefined
              ? t('settings.tutorial.at', {
                  number: stepNumber(step),
                  count: tutorial.steps.length,
                })
              : t(tutorial.completed ? 'settings.tutorial.completed' : 'settings.tutorial.skipped')}
          </text>
          {/* Both stay where they are: one tap never lands on the other. */}
          <Button
            id="settings-tutorial-skip"
            kind="quiet"
            label={t('tutorial.skip')}
            onTap={() => void set('tutorial', skip)}
            disabled={busy !== null || step === undefined}
          />
          <Button
            id="settings-tutorial-restart"
            kind="quiet"
            label={t('settings.tutorial.restart')}
            onTap={() =>
              void set('tutorial', async () => {
                await restart();
                onTutorialRestart?.();
              })
            }
            disabled={busy !== null || !begun}
          />
          {tutorialError !== null && (
            <text id="settings-tutorial-error" className="notice notice--error">
              {errorMessage(tutorialError)}
            </text>
          )}
        </>
      )}

      <text className="h2">{t('settings.account')}</text>
      <text id="settings-email" className="muted">
        {t('settings.account.email', { email: session.user.email })}
      </text>
      <TextField
        id="settings-name"
        label={t('settings.name')}
        value={name.current}
        onChange={(value) => (name.current = value)}
        error={fieldMessage(refused('name'), 'name')}
      />
      <Button
        id="settings-name-save"
        kind="quiet"
        label={t('settings.name.save')}
        onTap={() => void set('name', () => updateProfile(name.current))}
        disabled={busy !== null}
      />
      {said('name')}

      <text className="h2">{t('settings.password')}</text>
      <text className="muted">{t('settings.password.hint')}</text>
      <TextField
        key={`current-${passwordTurn}`}
        id="settings-current-password"
        label={t('settings.password.current')}
        type="password"
        value=""
        onChange={(value) => (currentPassword.current = value)}
        error={fieldMessage(refused('password'), 'current_password')}
      />
      <TextField
        key={`new-${passwordTurn}`}
        id="settings-new-password"
        label={t('settings.password.new')}
        type="password"
        value=""
        onChange={(value) => (password.current = value)}
        hint={t('auth.password.hint')}
        error={fieldMessage(refused('password'), 'password')}
      />
      <Button
        id="settings-password-save"
        kind="quiet"
        label={t('settings.password.save')}
        onTap={() => void savePassword()}
        disabled={busy !== null}
      />
      {said('password', 'settings.password.changed')}

      <text className="h2">{t('settings.sessions')}</text>
      <text className="muted">{t('settings.sessions.hint')}</text>
      {devices !== null && (
        <view id="settings-devices" className="card">
          {devices.map((device, index) => (
            <view key={device.id} className={index === 0 ? 'row' : 'row row--divided'}>
              <view className="settings__device">
                <text className="body">{deviceName(device)}</text>
                <text className="small">
                  {device.current ? t('settings.device.current') : lastUsed(device)}
                </text>
              </view>
              {!device.current && (
                <view
                  id={`settings-device-end-${index}`}
                  accessibility-element={true}
                  accessibility-label={t('settings.device.end.of', { what: deviceName(device) })}
                  accessibility-traits="button"
                  bindtap={() => void endDevice(device)}
                >
                  <text className="link">{t('settings.device.end')}</text>
                </view>
              )}
            </view>
          ))}
        </view>
      )}
      {said('device', 'settings.device.ended')}
      <Button
        id="settings-sessions-end"
        kind="quiet"
        label={t('settings.sessions.end')}
        onTap={() => void endOthers()}
        disabled={busy !== null}
      />
      {said('sessions', 'settings.sessions.ended')}

      <text className="h2">{t('settings.deletion')}</text>
      <text className="muted">{t('settings.deletion.hint')}</text>
      <TextField
        id="settings-deletion-password"
        label={t('settings.deletion.password')}
        type="password"
        value=""
        onChange={(value) => (deletionPassword.current = value)}
        error={fieldMessage(refused('deletion'), 'password')}
      />
      <Button
        id="settings-deletion-confirm"
        kind="danger"
        label={t('settings.deletion.confirm')}
        onTap={() => void erase()}
        disabled={busy !== null}
      />
      {said('deletion')}

      <view className="card settings__last">
        <view
          id="settings-sign-out"
          className="row"
          accessibility-element={true}
          accessibility-label={t('settings.sign_out')}
          accessibility-traits="button"
          bindtap={leave}
        >
          <text className="settings__sign-out">{t('settings.sign_out')}</text>
        </view>
        <view
          id="settings-help"
          className="row row--divided"
          accessibility-element={true}
          accessibility-label={t('settings.help')}
          accessibility-traits="button"
          bindtap={() => void readPage(helpUrl()).catch(() => undefined)}
        >
          <text className="body">{t('settings.help')}</text>
          <text className="muted">›</text>
        </view>
        <view
          id="settings-about"
          className="row row--divided"
          accessibility-element={true}
          accessibility-label={t('settings.about')}
          accessibility-traits="button"
          bindtap={() => void push('about')}
        >
          <text className="body">{t('settings.about')}</text>
          <text className="muted">›</text>
        </view>
      </view>
    </TabPage>
  );
}

/** One of the things to choose among, in a card: the chosen one is marked. */
function Choice({
  id,
  label,
  chosen,
  first,
  onTap,
}: {
  id: string;
  label: string;
  chosen: boolean;
  first: boolean;
  onTap: () => void;
}) {
  return (
    <view
      id={id}
      className={first ? 'row' : 'row row--divided'}
      accessibility-element={true}
      accessibility-label={chosen ? t('settings.chosen', { what: label }) : label}
      accessibility-traits="button"
      bindtap={onTap}
    >
      <text className="body">{label}</text>
      {chosen && <text className="settings__chosen">✓</text>}
    </view>
  );
}
