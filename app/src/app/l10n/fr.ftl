site_title = imkitchen

nav_screens = Écrans
nav_home = Accueil
nav_sign_out = Se déconnecter

## The public pages, which are www's

public_pages = Pages publiques
public_about = À propos d’imkitchen
public_help = Aide
public_terms = Conditions d’utilisation
public_privacy = Confidentialité

## Signing in, registering and a forgotten password

sign_in_meta_title = Connexion — imkitchen
sign_in_title = Connexion
sign_in_submit = Se connecter
sign_in_to_register = Pas encore de compte ? Créez-en un
sign_in_to_password_reset = Mot de passe oublié ?

register_meta_title = Créer un compte — imkitchen
register_title = Créer un compte
register_submit = Créer mon compte
register_to_sign_in = Déjà un compte ? Connectez-vous

password_reset_meta_title = Mot de passe oublié — imkitchen
password_reset_title = Mot de passe oublié
password_reset_ask = Recevoir un code
password_reset_submit = Changer mon mot de passe
password_reset_code_sent = Si { $email } a un compte, un code lui a été envoyé. Saisissez-le ci-dessous.
password_reset_to_sign_in = Retour à la connexion

auth_email = Adresse e-mail
auth_password = Mot de passe
auth_new_password = Nouveau mot de passe
auth_code = Code
auth_code_sent = Un code a été envoyé à { $email }. Saisissez-le ci-dessous.
auth_code_again = Recevoir un autre code
auth_code_other_address = Utiliser une autre adresse
auth_code_expired = Cela a pris trop de temps. Recommencez.
auth_failed = Ce n’est pas possible pour le moment. Réessayez dans un instant.

## What a user does, handed to the api

command_failed = Ce n’est pas possible pour le moment. Réessayez dans un instant.

## The tutorial

tutorial_meta_title = Tutoriel — imkitchen
tutorial_heading = Tutoriel
tutorial_title = Pour commencer
tutorial_text = Cinq étapes à travers imkitchen, faites avec vos propres recettes, dans l’ordre que vous voulez. Partez quand vous voulez : imkitchen se souvient où vous en êtes, sur tous vos appareils.
tutorial_done_title = Vous avez fait le tutoriel
tutorial_done_text = Toutes les étapes sont faites : imkitchen est à vous. Le tutoriel peut être recommencé depuis les réglages.
tutorial_step_of = Étape { $number } sur { $total }
tutorial_step_done = faite
tutorial_progress = { $done } sur { $total } faites
tutorial_all_steps = Toutes les étapes
tutorial_skip = Passer le tutoriel
tutorial_close = Fermer le tutoriel

tutorial_recipe = Écrire ou importer une recette
tutorial_recipe_text = Tout part de vos recettes : écrivez-en une, ou importez-la d’une page que vous aimez.
tutorial_recipe_write = Écrire une recette
tutorial_recipe_import = Importer une recette
tutorial_plat = Composer un plat
tutorial_plat_text = Un plat réunit des recettes, dans l’ordre où elles sont servies.
tutorial_plat_compose = Composer un plat
tutorial_settings = Régler votre liste
tutorial_settings_text = Changez pour combien de personnes vous cuisinez, combien de repas tient votre liste, ou choisissez la langue dans laquelle vous lisez.
tutorial_settings_open = Ouvrir les réglages
tutorial_list = Remplir votre liste
tutorial_list_text = Laissez imkitchen tirer vos repas parmi vos plats, selon vos réglages, ou choisissez un repas vous-même.
tutorial_list_generate = Aller à votre liste
tutorial_list_pick = Choisir un repas
tutorial_groceries = Faire les courses
tutorial_groceries_text = Ce que prend votre liste, additionné : cochez un article une fois qu’il est dans votre panier.
tutorial_groceries_open = Ouvrir les courses

## The screens

recipes_meta_title = Recettes — imkitchen
recipes_title = Recettes
recipes_new = Nouvelle recette
recipes_import = Importer
recipes_search_label = Titre ou ingrédient
recipes_search = Chercher
recipes_none = Vous n’avez pas encore de recette. Écrivez la première, ou importez-la d’un site que vous aimez.
recipes_none_found = Aucune recette n’est trouvée.
recipes_none_title = Votre livre de cuisine est vide
recipes_none_found_text = Rien ne correspond à « { $q } » dans les titres ou les ingrédients de vos recettes.
recipes_all = Toutes les recettes
recipes_more = Plus de recettes

recipe_minutes = { $minutes } min
recipe_serves =
    { $count ->
        [one] Pour { $count }
       *[other] Pour { $count }
    }
recipe_prep = Préparation
recipe_cook = Cuisson
recipe_servings = Portions
recipe_ingredients = Ingrédients
recipe_instructions = Étapes
recipe_edit = Modifier
recipe_delete = Supprimer…
recipe_delete_warning = La recette disparaît pour de bon, avec sa photo. Elle quitte les plats et la liste dont elle fait partie.
recipe_delete_confirm = Supprimer la recette
recipe_deleted = La recette est supprimée.
recipe_not_deleted = La recette n’a pas été supprimée
recipe_back = Retour
recipe_dishes_title = Dans vos plats
recipe_no_dish = Cette recette n’est dans aucun plat. Une liste générée est tirée de vos plats : faites-en un pour la voir sortir.
recipe_make_dish = En faire un plat
recipe_make_dish_new = En faire un nouveau plat
recipe_add_to_dish = Ajouter à un plat…
recipe_dish_pick = Plat
recipe_dish_add = Ajouter à ce plat
recipe_in_dish_now = Elle fait partie du plat { $name }.
recipe_dish_see = Voir le plat
recipe_no_ingredient = Cette recette ne liste aucun ingrédient.
recipe_step_uses = Ce que prend cette étape

recipe_new_meta_title = Nouvelle recette — imkitchen
recipe_new_title = Nouvelle recette
recipe_edit_meta_title = Modifier la recette — imkitchen
recipe_edit_title = Modifier la recette
recipe_title = Titre
recipe_description = Description
recipe_prep_minutes = Préparation (min)
recipe_cook_minutes = Cuisson (min)
recipe_ingredients_hint = Un ingrédient par ligne : combien, dans quelle unité, ce que c’est et, si vous voulez, comment il est préparé. Une ligne laissée vide n’est pas gardée.
recipe_ingredient_quantity = Qté
recipe_ingredient_unit = Unité
recipe_ingredient_name = Ingrédient
recipe_ingredient_note = Précision (haché, en dés…)
recipe_instructions_hint = Une étape par ligne, dans l’ordre où elles se font, chacune avec les minutes à attendre une fois faite quand il y a quelque chose à attendre, et une photo quand vous en avez une.
recipe_instruction_text = Étape { $number }
recipe_instruction_timer = Minuteur
recipe_instruction_picture = Photo de l’étape { $number }
recipe_more_rows = Plus de lignes
recipe_picture = Photo
recipe_picture_choose = Choisir une photo
recipe_picture_hint = Un JPEG, PNG, WebP ou GIF de 8 Mo au plus. Choisissez les photos en dernier, celles des étapes aussi : demander plus de lignes les oublie.
recipe_picture_remove = Retirer cette photo
recipe_save = Enregistrer la recette
recipe_cancel = Annuler
recipe_saved_without_picture = La recette est enregistrée, sans la photo.

import_meta_title = Importer une recette — imkitchen
import_title = Importer une recette
import_text = Collez l’adresse d’une page qui contient une recette. Elle devient l’une des vôtres, à modifier comme une recette que vous avez écrite.
import_url = Adresse de la page
import_submit = Importer la recette
import_page = La page elle-même
import_page_text = Certains sites ne répondent qu’au navigateur d’une personne. Ouvrez la page dans votre navigateur, affichez son code source (Ctrl+U, ou ⌥⌘U sur Mac), copiez-le en entier et collez-le ici. Ou enregistrez la page dans un fichier (« HTML seulement ») et choisissez-le.
import_page_source = Code source de la page
import_page_file = Ou la page enregistrée dans un fichier
import_page_too_large = Cette page pèse plus de 4 Mo : elle ne peut pas être importée.

dishes_meta_title = Plats — imkitchen
dishes_title = Plats
dishes_heading_lead = Vos
dishes_heading_em = plats
dishes_new = Nouveau plat
dishes_search_label = Nom d’un plat
dishes_none = Vous n’avez pas encore de plat. Composez le premier à partir de vos recettes.
dishes_none_found = Aucun plat n’est trouvé.
dishes_show = Ce qui est affiché
dishes_nothing = Un plat est fait de vos recettes, et une liste est tirée de vos plats. Écrivez votre première recette, ou importez-la d’un site que vous aimez.
dishes_made = { $name } est maintenant un plat.
dishes_apart_title = Pas encore dans un plat
dishes_apart_text = Une liste générée est tirée de vos plats : ces recettes ne sortiront pas tant qu’elles ne font pas partie de l’un d’eux.
dishes_apart_more = Il y en a d’autres : voir toutes les recettes
dishes_more = Plus de plats

dish_recipes = Recettes
dish_recipes_count =
    { $count ->
        [0] Aucune recette
        [one] { $count } recette
       *[other] { $count } recettes
    }
dish_no_recipe = Ce plat n’a plus de recette. Modifiez-le pour le recomposer.
dish_delete_warning = Le plat disparaît pour de bon. Ses recettes restent.
dish_delete_confirm = Supprimer le plat
dish_deleted = Le plat est supprimé.
dish_not_deleted = Le plat n’a pas été supprimé

dish_new_meta_title = Nouveau plat — imkitchen
dish_new_title = Nouveau plat
dish_edit_meta_title = Modifier le plat — imkitchen
dish_edit_title = Modifier le plat
dish_name = Nom
dish_chosen = Recettes du plat
dish_chosen_hint = Dans l’ordre où elles sont servies. Décochez une recette pour la retirer.
dish_chosen_none = Pas encore de recette : cochez-en ci-dessous.
dish_move_up = Servir { $title } plus tôt
dish_move_down = Servir { $title } plus tard
dish_others = Vos autres recettes
dish_others_hint = Cochez les recettes à ajouter : elles rejoignent le plat quand vous enregistrez, ou cherchez à nouveau.
dish_others_none = Aucune autre recette n’est trouvée.
dish_others_more = Seules les plus récentes sont affichées ici : cherchez pour en trouver une autre.
dish_no_recipe_yet = Vous n’avez pas encore de recette, et un plat se compose de vos recettes.
dish_lacking = Il manque une recette ?
dish_lacking_import = Importer depuis une page web
recipe_for_dish = Cette recette rejoint le plat que vous composez : vous y revenez une fois qu’elle est enregistrée.
recipe_back_to_dish = Retour au plat
dish_save = Enregistrer le plat

list_meta_title = Cuisine — imkitchen
list_title = Cuisine
list_heading_lead = Dans votre
list_heading_em = cuisine
list_generate = Générer ma liste
list_generate_hint = Générer tire vos repas au hasard parmi vos plats, selon vos réglages.
list_generate_meta_title = Générer ma liste — imkitchen
list_generate_once = Pour cette liste seulement : vos réglages restent tels quels.
list_generate_replaces =
    { $count ->
        [one] Votre liste contient { $count } repas : il est remplacé par ceux qui sont tirés. Vos courses suivent la liste, et ce que vous aviez coché est à racheter sauf si la nouvelle liste en demande autant.
       *[other] Votre liste contient { $count } repas : ils sont remplacés par ceux qui sont tirés. Vos courses suivent la liste, et ce que vous aviez coché est à racheter sauf si la nouvelle liste en demande autant.
    }
list_generate_confirm = Remplacer ma liste
list_put_on = Ajouter à ma liste
list_see = Voir ma liste
list_add = Ajouter un repas
list_none = Votre liste est vide. Générez-la, ou ajoutez les repas que vous choisissez.
list_none_title = Rien n’est encore prévu
list_meals =
    { $count ->
        [one] { $count } repas
       *[other] { $count } repas
    }
list_generated = Votre liste est générée.
list_added = Le repas est sur votre liste.
list_replaced = Le repas est remplacé.
list_removed = Le repas n’est plus sur votre liste.
list_cook_of = Cuisiner { $title }
list_replace = Remplacer
list_replace_of = Remplacer { $title }
list_remove = Retirer
list_remove_of = Retirer { $title }
list_cooking = En cours
list_back_to_step = Reprendre à l’étape { $number }

pick_add_meta_title = Ajouter un repas — imkitchen
pick_add_title = Ajouter un repas
pick_replace_meta_title = Remplacer un repas — imkitchen
pick_replace_title = Remplacer un repas
pick_replaces = À la place de { $title }.
pick_search_label = Nom, titre ou ingrédient
pick_choose = Choisir
pick_choose_of = Choisir { $title }
pick_none_found = Rien n’est trouvé.
pick_nothing = Vous n’avez pas encore de recette, et un repas est l’une de vos recettes ou l’un de vos plats.
pick_more = Seuls les plus récents sont affichés ici : cherchez pour en trouver un autre.

groceries_meta_title = Courses — imkitchen
groceries_title = Courses
groceries_heading_lead = Vos
groceries_heading_em = courses
groceries_text = Les ingrédients de votre liste, additionnés en ce qu’il y a à acheter.
groceries_none = Votre liste est vide : il n’y a rien à acheter.
groceries_none_title = Rien à acheter
groceries_fill = Remplir ma liste
groceries_in_basket = dans le panier
groceries_all_in = Tout est dans le panier.
groceries_called_for = La liste en demande { $amount }
groceries_changed = Votre liste a changé : voici ses courses telles qu’elles sont maintenant.
groceries_sort = Trier par rayon
groceries_aisles = Mes rayons
groceries_no_aisle = Sans rayon
groceries_place = Mettre { $name } dans un rayon

place_meta_title = Rayon d’un article — imkitchen
place_title = Où se trouve { $name } ?
place_text = Mettez-le dans un rayon une fois : il y est sur chaque liste qui en demande.
place_no_aisle = Sans rayon

aisles_meta_title = Rayons — imkitchen
aisles_title = Mes rayons
aisles_text = Les rayons de votre magasin, dans l’ordre où vous le parcourez. Vos courses se lisent rayon par rayon.
aisles_none_title = Pas encore de rayon
aisles_none = Créez les rayons de votre magasin, puis mettez chaque article de vos courses dans le sien.
aisles_name = Nom
aisles_rename = Renommer
aisles_up = Placer { $name } plus tôt
aisles_down = Placer { $name } plus tard
aisles_remove = Supprimer
aisles_remove_warning = Le rayon disparaît. Ce qui s’y trouvait est sans rayon, et reste à acheter.
aisles_remove_confirm = Supprimer le rayon
aisles_new = Nouveau rayon
aisles_make = Ajouter le rayon
aisles_full = Vous avez autant de rayons que possible. Supprimez-en un pour en ajouter un autre.
aisles_back = Retour aux courses

settings_meta_title = Réglages — imkitchen
settings_title = Réglages
settings_saved = Enregistré.
settings_save = Enregistrer

settings_list = Votre liste
settings_list_hint = Comment votre liste est générée. La liste actuelle reste telle quelle : la prochaine générée suivra.
settings_servings = Personnes à table
settings_meals = Repas dans une liste

settings_language = Langue
settings_language_hint = La langue dans laquelle imkitchen se lit, sur tous les appareils où vous vous connectez.
settings_language_device = La langue de l’appareil

settings_tutorial = Tutoriel
settings_tutorial_at = Vous en êtes à l’étape { $number } sur { $total }.
settings_tutorial_continue = Continuer le tutoriel
settings_tutorial_skipped = Vous avez passé le tutoriel.
settings_tutorial_completed = Vous avez fait toutes les étapes du tutoriel.
settings_tutorial_skipped_now = Le tutoriel est passé.
settings_tutorial_restart = Recommencer le tutoriel

settings_account = Votre compte
settings_account_email = Vous vous connectez avec { $email }.
settings_name = Nom
settings_name_save = Enregistrer le nom
settings_password = Mot de passe
settings_password_hint = Un nouveau mot de passe demande l’actuel. Tous les autres appareils sont déconnectés.
settings_current_password = Mot de passe actuel
settings_new_password = Nouveau mot de passe
settings_password_save = Changer le mot de passe
settings_password_changed = Le mot de passe est changé.
settings_sessions = Appareils
settings_sessions_hint = Là où votre compte est connecté.
settings_device_unknown = Appareil inconnu
settings_device_current = Cet appareil
settings_device_used =
    { $days ->
        [0] Utilisé dans les dernières 24 heures
        [one] Utilisé il y a environ un jour
       *[other] Utilisé il y a environ { $days } jours
    }
settings_device_end = Déconnecter
settings_device_ended = L’appareil est déconnecté.
settings_sessions_end = Se déconnecter partout ailleurs
settings_sessions_ended = Tous les autres appareils sont déconnectés.

settings_deletion = Supprimer votre compte
settings_deletion_hint = Votre compte disparaît pour de bon, avec vos recettes, vos plats, votre liste et vos courses. Tous les appareils sont déconnectés.
settings_deletion_password = Votre mot de passe
settings_deletion_confirm = Supprimer mon compte

## Cooking

recipe_cook_it = Cuisiner
cook_meta_title = En cuisine — imkitchen
cook_stop = Arrêter de cuisiner
cook_asleep = Ce navigateur ne garde pas l’écran allumé : il peut s’éteindre pendant que vous cuisinez.
cook_no_step = Cette recette n’a pas d’étape.
cook_no_step_text = Ajoutez ses étapes pour la cuisiner une à la fois.
cook_step = Étape { $number }
cook_step_of = Étape { $number } sur { $total }
cook_timer = Puis attendre { $minutes } min
cook_timer_start = Lancer le minuteur
cook_timer_stop = Arrêter
cook_timer_over = Le minuteur est terminé
cook_timer_over_of = Le minuteur de l’étape { $number } est terminé.
cook_previous = Précédente
cook_next = Suivante
cook_finish = Terminer
cook_choose_meta_title = Cuisiner un plat — imkitchen
cook_choose = Quelle recette cuisinez-vous ?

## Not found

not_found_title = Cette page n’existe pas
not_found_text = Son adresse a peut-être changé, ou n’en a jamais été une.
back_to_kitchen = Retour à la cuisine

## Without network

offline_meta_title = Pas de réseau — imkitchen
offline_title = Cette page n’a pas encore été lue sur cet appareil
offline_text = Le réseau est absent. Ce que vous avez déjà lu ici, une recette et sa préparation, vos courses, s’ouvre sans lui.
offline_again = Réessayer
