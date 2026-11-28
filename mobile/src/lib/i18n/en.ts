export const en = {
  'tabs.recipes': 'Recipes',
  'tabs.dishes': 'Dishes',
  'tabs.list': 'List',
  'tabs.groceries': 'Groceries',
  'tabs.settings': 'Settings',

  'recipes.empty': 'Your recipes will be here, written by hand or imported.',
  'dishes.empty': 'Your dishes will be here, each made of the recipes you cook together.',
  'list.empty': 'The meals you plan to cook will be here.',
  'groceries.empty': 'What to buy for your list will be here.',
  'settings.account': 'Your account',
  'settings.account.email': 'You sign in with %{email}.',
  'settings.sign_out': 'Sign out',
  'settings.about': 'About',

  'about.title': 'About',
  'about.version': 'Version',
  'about.platform': 'Platform',
  'about.language': 'Language',
  'about.theme': 'Theme',
  'about.theme.light': 'Light',
  'about.theme.dark': 'Dark',

  'auth.sign_in.title': 'Sign in',
  'auth.sign_in.submit': 'Sign in',
  'auth.sign_in.to_register': 'No account yet? Create one',
  'auth.register.title': 'Create an account',
  'auth.register.submit': 'Create my account',
  'auth.register.to_sign_in': 'Already have an account? Sign in',
  'auth.email': 'Email',
  'auth.password': 'Password',
  'auth.password.hint': 'At least 8 characters.',
  'auth.code': 'Code',
  'auth.code_sent': 'A code was mailed to this address. Type it below.',
  'auth.code.missing': 'Type the code you were mailed.',
  'auth.code.resend': 'Send a new code',

  'offline.banner': 'You are offline.',
  'error.offline': 'imkitchen cannot be reached. Check your connection and try again.',
  'error.unexpected': 'This is not possible right now. Try again in a moment.',

  'common.back': 'Back',
  'common.retry': 'Retry',
};

export type MessageKey = keyof typeof en;
