import { useRef, useState } from '@lynx-js/react';

import { register, resetPassword, signIn } from '../../lib/api/auth.js';
import { ApiError, errorMessage, fieldMessage } from '../../lib/api/client.js';
import { t } from '../../lib/i18n/index.js';
import { readWww } from '../../lib/web-page.js';
import { Button } from '../../ui/Button.js';
import { Screen } from '../../ui/Screen.js';
import { TextField } from '../../ui/TextField.js';

/** Which of the three the form does. */
type Doing = 'sign_in' | 'register' | 'reset';

/** The api mailed a code a moment ago and will not mail another yet. */
const CODE_RECENTLY_SENT = 'code_recently_sent';

/**
 * What the app shows whoever is not signed in: one form that signs in or
 * creates an account. Signing in is one step, the address and its password,
 * and no code is mailed for it, but to an administrator, whom the api asks
 * one. Creating an account takes two: the address and a password, to which
 * the api mails a code, then the code. What the api refuses is said as it
 * words it, a field that is not valid under the field.
 *
 * Who forgot their password is led from the sign-in form to a third one,
 * which goes as creating an account does: the address and a new password,
 * then the code, which signs them in.
 *
 * Once a code was mailed the screen asks the code and nothing else: what was
 * typed before stays here and goes to the api again with it. From there
 * another code is asked for, or the form is shown again to correct the
 * address.
 *
 * Under the form, whatever it asks, the terms of use and the privacy policy
 * of www: an account is made here, and who makes it is shown what it is made
 * under before they do.
 *
 * A session opened is kept by `signIn` / `register` / `resetPassword`; the
 * shell hears of it (`onSessionChange`) and takes the place of this screen.
 */
export function Auth() {
  const [doing, setDoing] = useState<Doing>('sign_in');
  // Whether the code is asked for, alone: once one was mailed.
  const [asksCode, setAsksCode] = useState(false);
  const [codeSent, setCodeSent] = useState(false);
  const [codeMissing, setCodeMissing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<unknown>(null);
  // The fields keep their own text: nothing is rendered again as it is typed.
  const email = useRef('');
  const password = useRef('');
  const code = useRef('');

  const registering = doing === 'register';
  const resetting = doing === 'reset';

  /** Hands the form to the api; `again` asks for a new code. */
  const attempt = async (again: boolean) => {
    if (busy) return;
    const typed = asksCode && !again ? code.current.trim() : undefined;
    setFailure(null);
    setCodeSent(false);
    setCodeMissing(typed === '');
    if (typed === '') return;

    setBusy(true);
    try {
      const credentials = { email: email.current, password: password.current, code: typed };
      const opening = await (resetting
        ? resetPassword(credentials)
        : registering
          ? register(credentials)
          : signIn(credentials));
      if (opening.status === 'code_sent') {
        setAsksCode(true);
        setCodeSent(true);
      }
    } catch (err) {
      setFailure(err);
      if (err instanceof ApiError) {
        // The code mailed a moment ago is still the one to type.
        if (err.code === CODE_RECENTLY_SENT) setAsksCode(true);
        // What the api says of the address or of the password is corrected
        // where they are typed.
        else if (err.field('email') || err.field('password')) correct();
      }
    } finally {
      setBusy(false);
    }
  };

  const submit = () => void attempt(false);

  /** The form again, from the screen of the code: the password is typed anew. */
  const correct = () => {
    setAsksCode(false);
    setCodeSent(false);
    setCodeMissing(false);
    password.current = '';
    code.current = '';
  };

  const turn = (to: Doing) => {
    if (busy) return;
    // The password of the account and a new one are not the same field.
    if (resetting || to === 'reset') password.current = '';
    setDoing(to);
    setAsksCode(false);
    setCodeSent(false);
    setCodeMissing(false);
    setFailure(null);
    code.current = '';
  };

  const title = resetting
    ? 'auth.reset.title'
    : registering
      ? 'auth.register.title'
      : 'auth.sign_in.title';
  const button = resetting
    ? asksCode
      ? 'auth.reset.submit'
      : 'auth.reset.ask'
    : registering
      ? 'auth.register.submit'
      : 'auth.sign_in.submit';
  // Where the code was mailed. A forgotten password does not say whether the
  // address has an account.
  const mailedTo = t(resetting ? 'auth.reset.code_sent' : 'auth.code_sent', {
    email: email.current.trim(),
  });

  return (
    <Screen>
      <scroll-view className="shell__scroll" scroll-orientation="vertical">
        <view className="content auth">
          <view className="blob auth__shape" />
          <view className="blob blob--sun auth__dot" />
          <text className="auth__brand">imkitchen</text>
          <text id="auth-title" className="h1 auth__title">
            {t(title)}
          </text>
          {failure !== null && (
            <text id="auth-error" className="notice notice--error">
              {errorMessage(failure)}
            </text>
          )}
          {asksCode ? (
            <>
              {/* Said as done when the code was just mailed, as a reminder after that. */}
              <text
                id="auth-code-sent"
                className={codeSent ? 'notice notice--done' : 'auth__mailed'}
              >
                {mailedTo}
              </text>
              <TextField
                id="auth-code"
                label={t('auth.code')}
                value=""
                onChange={(value) => (code.current = value)}
                type="number"
                maxlength={12}
                confirmType="go"
                onConfirm={submit}
                error={codeMissing ? t('auth.code.missing') : fieldMessage(failure, 'code')}
              />
              <Button id="auth-submit" label={t(button)} onTap={submit} disabled={busy} />
              <text
                id="auth-resend"
                className="link auth__link"
                accessibility-element={true}
                accessibility-traits="button"
                bindtap={() => void attempt(true)}
              >
                {t('auth.code.resend')}
              </text>
              <text
                id="auth-correct"
                className="link auth__link"
                accessibility-element={true}
                accessibility-traits="button"
                bindtap={() => {
                  if (busy) return;
                  setFailure(null);
                  correct();
                }}
              >
                {t('auth.code.other_address')}
              </text>
            </>
          ) : (
            <>
              <TextField
                id="auth-email"
                label={t('auth.email')}
                // What was typed, back from the screen of the code.
                value={email.current}
                onChange={(value) => (email.current = value)}
                type="email"
                maxlength={254}
                confirmType="next"
                error={fieldMessage(failure, 'email')}
              />
              <TextField
                // A new field, and an empty one, for the new password.
                key={resetting ? 'new' : 'known'}
                id="auth-password"
                label={t(resetting ? 'auth.reset.password' : 'auth.password')}
                value=""
                onChange={(value) => (password.current = value)}
                type="password"
                maxlength={128}
                confirmType="go"
                onConfirm={submit}
                hint={registering || resetting ? t('auth.password.hint') : undefined}
                error={fieldMessage(failure, 'password')}
              />
              <Button id="auth-submit" label={t(button)} onTap={submit} disabled={busy} />
              {doing === 'sign_in' && (
                <text
                  id="auth-forgot"
                  className="link auth__link"
                  accessibility-element={true}
                  accessibility-traits="button"
                  bindtap={() => turn('reset')}
                >
                  {t('auth.sign_in.to_reset')}
                </text>
              )}
              <text
                id="auth-turn"
                className="link auth__link"
                accessibility-element={true}
                accessibility-traits="button"
                bindtap={() => turn(doing === 'sign_in' ? 'register' : 'sign_in')}
              >
                {t(
                  resetting
                    ? 'auth.reset.to_sign_in'
                    : registering
                      ? 'auth.register.to_sign_in'
                      : 'auth.sign_in.to_register'
                )}
              </text>
            </>
          )}
          <view className="auth__legal">
            <text
              id="auth-terms"
              className="link auth__legal-link"
              accessibility-element={true}
              accessibility-traits="link"
              bindtap={() => readWww('terms')}
            >
              {t('legal.terms')}
            </text>
            <text
              id="auth-privacy"
              className="link auth__legal-link"
              accessibility-element={true}
              accessibility-traits="link"
              bindtap={() => readWww('privacy')}
            >
              {t('legal.privacy')}
            </text>
          </view>
        </view>
      </scroll-view>
    </Screen>
  );
}
