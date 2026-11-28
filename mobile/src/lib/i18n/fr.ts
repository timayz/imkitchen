import type { MessageKey } from './en.js';

export const fr: Record<MessageKey, string> = {
  'tabs.recipes': 'Recettes',
  'tabs.dishes': 'Plats',
  'tabs.list': 'Liste',
  'tabs.groceries': 'Courses',
  'tabs.settings': 'Réglages',

  'recipes.empty': 'Vos recettes seront ici, écrites à la main ou importées.',
  'dishes.empty': 'Vos plats seront ici, chacun fait des recettes que vous cuisinez ensemble.',
  'list.empty': 'Les repas que vous prévoyez de cuisiner seront ici.',
  'groceries.empty': 'Ce qu’il faut acheter pour votre liste sera ici.',
  'settings.account': 'Votre compte',
  'settings.account.email': 'Vous vous connectez avec %{email}.',
  'settings.sign_out': 'Se déconnecter',
  'settings.about': 'À propos',

  'about.title': 'À propos',
  'about.version': 'Version',
  'about.platform': 'Plateforme',
  'about.language': 'Langue',
  'about.theme': 'Thème',
  'about.theme.light': 'Clair',
  'about.theme.dark': 'Sombre',

  'auth.sign_in.title': 'Connexion',
  'auth.sign_in.submit': 'Se connecter',
  'auth.sign_in.to_register': 'Pas encore de compte ? Créez-en un',
  'auth.register.title': 'Créer un compte',
  'auth.register.submit': 'Créer mon compte',
  'auth.register.to_sign_in': 'Déjà un compte ? Connectez-vous',
  'auth.email': 'Adresse e-mail',
  'auth.password': 'Mot de passe',
  'auth.password.hint': 'Au moins 8 caractères.',
  'auth.code': 'Code',
  'auth.code_sent': 'Un code a été envoyé à cette adresse. Saisissez-le ci-dessous.',
  'auth.code.missing': 'Saisissez le code que vous avez reçu.',
  'auth.code.resend': 'Envoyer un nouveau code',

  'offline.banner': 'Vous êtes hors ligne.',
  'error.offline': 'imkitchen est injoignable. Vérifiez votre connexion et réessayez.',
  'error.unexpected': 'Ce n’est pas possible pour le moment. Réessayez dans un instant.',

  'common.back': 'Retour',
  'common.retry': 'Réessayer',
};
