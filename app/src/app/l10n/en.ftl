site_title = imkitchen

nav_screens = Screens
nav_home = Home
nav_sign_out = Sign out

## The public pages, which are www's

public_pages = Public pages
public_about = About imkitchen
public_help = Help
public_terms = Terms of use
public_privacy = Privacy

## Signing in, registering and a forgotten password

sign_in_meta_title = Sign in — imkitchen
sign_in_title = Sign in
sign_in_submit = Sign in
sign_in_to_register = No account yet? Create one
sign_in_to_password_reset = Forgot your password?

register_meta_title = Create an account — imkitchen
register_title = Create an account
register_submit = Create my account
register_to_sign_in = Already have an account? Sign in

password_reset_meta_title = Forgotten password — imkitchen
password_reset_title = Forgotten password
password_reset_ask = Mail me a code
password_reset_submit = Change my password
password_reset_code_sent = If { $email } has an account, a code was mailed to it. Type it below.
password_reset_to_sign_in = Back to sign in

auth_email = Email
auth_password = Password
auth_new_password = New password
auth_code = Code
auth_code_sent = A code was mailed to { $email }. Type it below.
auth_code_again = Mail me another code
auth_code_other_address = Use another address
auth_code_expired = This took too long. Start again.
auth_failed = This is not possible right now. Try again in a moment.

## What a user does, handed to the api

command_failed = This is not possible right now. Try again in a moment.

## The tutorial

tutorial_meta_title = Tutorial — imkitchen
tutorial_heading = Tutorial
tutorial_title = Get started
tutorial_text = Five steps through imkitchen, done with your own recipes, in any order. Leave whenever you like: imkitchen remembers where you are, on every device.
tutorial_done_title = You went through the tutorial
tutorial_done_text = Every step is done: imkitchen is yours. The tutorial can be started over from the settings.
tutorial_step_of = Step { $number } of { $total }
tutorial_step_done = done
tutorial_progress = { $done } of { $total } done
tutorial_all_steps = All the steps
tutorial_skip = Skip the tutorial
tutorial_close = Close the tutorial

tutorial_recipe = Write or import a recipe
tutorial_recipe_text = Everything starts with your recipes: write one, or import it from a page you like.
tutorial_recipe_write = Write a recipe
tutorial_recipe_import = Import a recipe
tutorial_plat = Compose a dish
tutorial_plat_text = A dish brings recipes together, in the order they are served.
tutorial_plat_compose = Compose a dish
tutorial_settings = Set up your list
tutorial_settings_text = Change how many people you cook for, how many meals your list holds, or choose the language you read.
tutorial_settings_open = Open the settings
tutorial_list = Fill your list
tutorial_list_text = Let imkitchen draw your meals from your dishes, as your settings say, or pick a meal yourself.
tutorial_list_generate = Go to your list
tutorial_list_pick = Pick a meal
tutorial_groceries = Do the groceries
tutorial_groceries_text = What your list takes, added up: check an item once it is in your basket.
tutorial_groceries_open = Open the groceries

## The screens

recipes_meta_title = Recipes — imkitchen
recipes_title = Recipes
recipes_new = New recipe
recipes_import = Import
recipes_search_label = Title or ingredient
recipes_search = Search
recipes_none = You have no recipe yet. Write your first one, or import it from a site you like.
recipes_none_found = No recipe is found.
recipes_none_title = Your cookbook is empty
recipes_none_found_text = Nothing matches “{ $q }” in the titles or the ingredients of your recipes.
recipes_all = All the recipes
recipes_more = More recipes

recipe_minutes = { $minutes } min
recipe_serves =
    { $count ->
        [one] For { $count }
       *[other] For { $count }
    }
recipe_prep = Preparation
recipe_cook = Cooking
recipe_servings = Servings
recipe_ingredients = Ingredients
recipe_instructions = Steps
recipe_edit = Edit
recipe_delete = Delete…
recipe_delete_warning = The recipe is gone for good, with its picture. It leaves the dishes and the list it is part of.
recipe_delete_confirm = Delete the recipe
recipe_deleted = The recipe is deleted.
recipe_not_deleted = The recipe was not deleted
recipe_back = Back
recipe_dishes_title = In your dishes
recipe_no_dish = This recipe is in no dish yet. A generated list draws from your dishes: make it one to see it come up.
recipe_make_dish = Make it a dish
recipe_make_dish_new = Make a new dish of it
recipe_add_to_dish = Add to a dish…
recipe_dish_pick = Dish
recipe_dish_add = Add to this dish
recipe_in_dish_now = It is part of the dish { $name }.
recipe_dish_see = See the dish
recipe_no_ingredient = This recipe lists no ingredient.
recipe_step_uses = What this step takes

recipe_new_meta_title = New recipe — imkitchen
recipe_new_title = New recipe
recipe_edit_meta_title = Edit the recipe — imkitchen
recipe_edit_title = Edit the recipe
recipe_title = Title
recipe_description = Description
recipe_prep_minutes = Preparation (min)
recipe_cook_minutes = Cooking (min)
recipe_ingredients_hint = One ingredient per row: how much of it, in what unit, what it is and, if you like, how it is prepared. A row left blank is left out.
recipe_ingredient_quantity = Qty
recipe_ingredient_unit = Unit
recipe_ingredient_name = Ingredient
recipe_ingredient_note = Note (chopped, diced…)
recipe_instructions_hint = One step per row, in the order they are made, each with the minutes to wait once it is done when there is something to wait for, and a picture when you have one.
recipe_instruction_text = Step { $number }
recipe_instruction_timer = Timer
recipe_instruction_picture = Picture of step { $number }
recipe_more_rows = More rows
recipe_picture = Picture
recipe_picture_choose = Choose a picture
recipe_picture_hint = A JPEG, PNG, WebP or GIF of 8 MB at most. Choose the pictures last, those of the steps too: asking for more rows forgets them.
recipe_picture_remove = Remove this picture
recipe_save = Save the recipe
recipe_cancel = Cancel
recipe_saved_without_picture = The recipe is saved, without the picture.

import_meta_title = Import a recipe — imkitchen
import_title = Import a recipe
import_text = Paste the address of a page that holds a recipe. It becomes one of yours, to edit like one you wrote.
import_url = Address of the page
import_submit = Import the recipe
import_page = The page itself
import_page_text = Some sites only answer the browser of a person. Open the page in your browser, show its source (Ctrl+U, or ⌥⌘U on a Mac), copy all of it and paste it here. Or save the page as a file (“HTML only”) and choose it.
import_page_source = Source of the page
import_page_file = Or the page saved as a file
import_page_too_large = This page is more than 4 MB: it cannot be imported.

dishes_meta_title = Dishes — imkitchen
dishes_title = Dishes
dishes_heading_lead = Your
dishes_heading_em = dishes
dishes_new = New dish
dishes_search_label = Name of a dish
dishes_none = You have no dish yet. Compose your first one from your recipes.
dishes_none_found = No dish is found.
dishes_show = What is shown
dishes_nothing = A dish is made of your recipes, and a list is drawn from your dishes. Write your first recipe, or import it from a site you like.
dishes_made = { $name } is a dish now.
dishes_apart_title = Not in a dish yet
dishes_apart_text = A generated list draws from your dishes: these recipes will not come up until they are part of one.
dishes_apart_more = There are more: see all the recipes
dishes_more = More dishes

dish_recipes = Recipes
dish_recipes_count =
    { $count ->
        [0] No recipe
        [one] { $count } recipe
       *[other] { $count } recipes
    }
dish_no_recipe = This dish has no recipe left. Edit it to compose it again.
dish_delete_warning = The dish is gone for good. Its recipes stay.
dish_delete_confirm = Delete the dish
dish_deleted = The dish is deleted.
dish_not_deleted = The dish was not deleted

dish_new_meta_title = New dish — imkitchen
dish_new_title = New dish
dish_edit_meta_title = Edit the dish — imkitchen
dish_edit_title = Edit the dish
dish_name = Name
dish_chosen = Recipes of the dish
dish_chosen_hint = In the order they are served. Untick a recipe to take it out.
dish_chosen_none = No recipe yet: tick some below.
dish_move_up = Serve { $title } earlier
dish_move_down = Serve { $title } later
dish_others = Your other recipes
dish_others_hint = Tick the recipes to add: they join the dish when you save, or search again.
dish_others_none = No other recipe is found.
dish_others_more = Only the most recent are shown here: search to find another.
dish_no_recipe_yet = You have no recipe yet, and a dish is composed of your recipes.
dish_lacking = A recipe is missing?
dish_lacking_import = Import from a web page
recipe_for_dish = This recipe joins the dish you are composing: you are taken back to it once it is saved.
recipe_back_to_dish = Back to the dish
dish_save = Save the dish

list_meta_title = Kitchen — imkitchen
list_title = Kitchen
list_heading_lead = In your
list_heading_em = kitchen
list_generate = Generate my list
list_generate_hint = Generating draws your meals at random from your dishes, as your settings say.
list_generate_meta_title = Generate my list — imkitchen
list_generate_once = For this list only: your settings stay as they are.
list_generate_replaces =
    { $count ->
        [one] Your list holds { $count } meal: it is replaced by the ones drawn. Your groceries follow the list, and what you checked off is to buy again unless the new list takes as much of it.
       *[other] Your list holds { $count } meals: they are replaced by the ones drawn. Your groceries follow the list, and what you checked off is to buy again unless the new list takes as much of it.
    }
list_generate_confirm = Replace my list
list_put_on = Add to my list
list_see = See my list
list_add = Add a meal
list_none = Your list is empty. Generate it, or add the meals you choose.
list_none_title = Nothing is planned yet
list_meals =
    { $count ->
        [one] { $count } meal
       *[other] { $count } meals
    }
list_generated = Your list is generated.
list_added = The meal is on your list.
list_replaced = The meal is replaced.
list_removed = The meal is off your list.
list_cook_of = Cook { $title }
list_replace = Replace
list_replace_of = Replace { $title }
list_remove = Remove
list_remove_of = Remove { $title }
list_cooking = Being cooked
list_back_to_step = Back to step { $number }

pick_add_meta_title = Add a meal — imkitchen
pick_add_title = Add a meal
pick_replace_meta_title = Replace a meal — imkitchen
pick_replace_title = Replace a meal
pick_replaces = In place of { $title }.
pick_search_label = Name, title or ingredient
pick_choose = Choose
pick_choose_of = Choose { $title }
pick_none_found = Nothing is found.
pick_nothing = You have no recipe yet, and a meal is one of your recipes or of your dishes.
pick_more = Only the most recent are shown here: search to find another.

groceries_meta_title = Groceries — imkitchen
groceries_title = Groceries
groceries_heading_lead = Your
groceries_heading_em = groceries
groceries_text = The ingredients of your list, added up into what there is to buy.
groceries_none = Your list is empty: there is nothing to buy.
groceries_none_title = Nothing to buy
groceries_fill = Fill my list
groceries_in_basket = in the basket
groceries_all_in = Everything is in the basket.
groceries_called_for = The list calls for { $amount }
groceries_changed = Your list changed: here are its groceries as they now stand.
groceries_sort = Sort by aisle
groceries_aisles = My aisles
groceries_no_aisle = No aisle
groceries_place = Put { $name } in an aisle

place_meta_title = Aisle of an item — imkitchen
place_title = Where is { $name }?
place_text = Put it in an aisle once: it is there on every list that calls for it.
place_no_aisle = No aisle

aisles_meta_title = Aisles — imkitchen
aisles_title = My aisles
aisles_text = The aisles of your store, in the order you walk it. Your groceries are read aisle by aisle.
aisles_none_title = No aisle yet
aisles_none = Make the aisles of your store, then put each item of your groceries in its own.
aisles_name = Name
aisles_rename = Rename
aisles_up = Move { $name } earlier
aisles_down = Move { $name } later
aisles_remove = Remove
aisles_remove_warning = The aisle is gone. What was in it is in no aisle, and still to buy.
aisles_remove_confirm = Remove the aisle
aisles_new = New aisle
aisles_make = Add the aisle
aisles_full = You have as many aisles as you can have. Remove one to add another.
aisles_back = Back to the groceries

settings_meta_title = Settings — imkitchen
settings_title = Settings
settings_saved = Saved.
settings_save = Save

settings_list = Your list
settings_list_hint = How your list is generated. The list as it stands is left as it is: the next one generated follows.
settings_servings = People to cook for
settings_meals = Meals in a list

settings_language = Language
settings_language_hint = The language imkitchen is read in, on every device you sign in on.
settings_language_device = The language of the device

settings_tutorial = Tutorial
settings_tutorial_at = You are at step { $number } of { $total }.
settings_tutorial_continue = Continue the tutorial
settings_tutorial_skipped = You skipped the tutorial.
settings_tutorial_completed = You went through every step of the tutorial.
settings_tutorial_skipped_now = The tutorial is skipped.
settings_tutorial_restart = Start the tutorial over

settings_account = Your account
settings_account_email = You sign in with { $email }.
settings_name = Name
settings_name_save = Save the name
settings_password = Password
settings_password_hint = A new password takes the current one. Every other device is signed out.
settings_current_password = Current password
settings_new_password = New password
settings_password_save = Change the password
settings_password_changed = The password is changed.
settings_sessions = Devices
settings_sessions_hint = Where your account is signed in.
settings_device_unknown = Unknown device
settings_device_current = This device
settings_device_used =
    { $days ->
        [0] Used in the last day
        [one] Last used about a day ago
       *[other] Last used about { $days } days ago
    }
settings_device_end = Sign out
settings_device_ended = The device is signed out.
settings_sessions_end = Sign out everywhere else
settings_sessions_ended = Every other device is signed out.

settings_deletion = Delete your account
settings_deletion_hint = Your account is gone for good, with your recipes, your dishes, your list and your groceries. Every device is signed out.
settings_deletion_password = Your password
settings_deletion_confirm = Delete my account

## Cooking

recipe_cook_it = Cook
cook_meta_title = Cooking — imkitchen
cook_stop = Stop cooking
cook_asleep = This browser does not keep the screen awake: it may go dark while you cook.
cook_no_step = This recipe has no step.
cook_no_step_text = Add its steps to cook it one at a time.
cook_step = Step { $number }
cook_step_of = Step { $number } of { $total }
cook_timer = Then wait { $minutes } min
cook_timer_start = Start the timer
cook_timer_stop = Stop
cook_timer_over = The timer is over
cook_timer_over_of = The timer of step { $number } is over.
cook_previous = Previous
cook_next = Next
cook_finish = Finish
cook_choose_meta_title = Cook a dish — imkitchen
cook_choose = Which recipe do you cook?

## Not found

not_found_title = This page does not exist
not_found_text = The address may have changed, or never was one.
back_to_kitchen = Back to the kitchen

## Without network

offline_meta_title = No network — imkitchen
offline_title = This page was not read on this device yet
offline_text = The network is away. What you already read here, a recipe and its cooking, your groceries, opens without it.
offline_again = Try again
