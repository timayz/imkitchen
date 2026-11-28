import { useRef, useState } from '@lynx-js/react';

import { register, signIn } from '../../lib/api/auth.js';
import { errorMessage, fieldMessage } from '../../lib/api/client.js';
import { t } from '../../lib/i18n/index.js';
import { Button } from '../../ui/Button.js';
import { Screen } from '../../ui/Screen.js';
import { TextField } from '../../ui/TextField.js';

/** Which of the two the form does. */
type Doing = 'sign_in' | 'register';

/**
 * What the app shows whoever is not signed in: one form that signs in or
 * creates an account. Both are the api's and take the same two steps: the
 * address and its password, to which the api mails a code, then the same
 * again with the code. What the api refuses is said as it words it, a field
 * that is not valid under the field.
 *
 * A session opened is kept by `signIn` / `register`; the shell hears of it
 * (`onSessionChange`) and takes the place of this screen.
 */
export function Auth() {
  const [doing, setDoing] = useState<Doing>('sign_in');
  // Whether the code is asked for: once one was mailed.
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
      const opening = await (registering ? register(credentials) : signIn(credentials));
      if (opening.status === 'code_sent') {
        setAsksCode(true);
        setCodeSent(true);
      }
    } catch (err) {
      setFailure(err);
    } finally {
      setBusy(false);
    }
  };

  const submit = () => void attempt(false);

  const turn = () => {
    if (busy) return;
    setDoing(registering ? 'sign_in' : 'register');
    setAsksCode(false);
    setCodeSent(false);
    setCodeMissing(false);
    setFailure(null);
    code.current = '';
  };

  return (
    <Screen>
      <scroll-view className="shell__scroll" scroll-orientation="vertical">
        <view className="content auth">
          <text className="auth__brand">imkitchen</text>
          <text id="auth-title" className="h1">
            {t(registering ? 'auth.register.title' : 'auth.sign_in.title')}
          </text>
          {failure !== null && (
            <text id="auth-error" className="notice notice--error">
              {errorMessage(failure)}
            </text>
          )}
          {codeSent && (
            <text id="auth-code-sent" className="notice notice--done">
              {t('auth.code_sent')}
            </text>
          )}
          <TextField
            id="auth-email"
            label={t('auth.email')}
            value=""
            onChange={(value) => (email.current = value)}
            type="email"
            maxlength={254}
            confirmType="next"
            error={fieldMessage(failure, 'email')}
          />
          <TextField
            id="auth-password"
            label={t('auth.password')}
            value=""
            onChange={(value) => (password.current = value)}
            type="password"
            maxlength={128}
            confirmType={asksCode ? 'next' : 'go'}
            onConfirm={asksCode ? undefined : submit}
            hint={registering ? t('auth.password.hint') : undefined}
            error={fieldMessage(failure, 'password')}
          />
          {asksCode && (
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
          )}
          <Button
            id="auth-submit"
            label={t(registering ? 'auth.register.submit' : 'auth.sign_in.submit')}
            onTap={submit}
            disabled={busy}
          />
          {asksCode && (
            <text
              id="auth-resend"
              className="link auth__link"
              accessibility-element={true}
              accessibility-traits="button"
              bindtap={() => void attempt(true)}
            >
              {t('auth.code.resend')}
            </text>
          )}
          <text
            id="auth-turn"
            className="link auth__link"
            accessibility-element={true}
            accessibility-traits="button"
            bindtap={turn}
          >
            {t(registering ? 'auth.register.to_sign_in' : 'auth.sign_in.to_register')}
          </text>
        </view>
      </scroll-view>
    </Screen>
  );
}
