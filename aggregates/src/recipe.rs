//! The recipes: each one a user's own. There is no sharing: nobody but its
//! owner reads a recipe or changes it.

pub mod name;
pub mod units;
pub mod uses;

use bitcode::{Decode, Encode};

use crate::image::RecipeImage;

/// One recipe of one user, under a fresh id (`evento::create`). Times are
/// minutes, 0 when the recipe says none.
#[evento::aggregate(name = "imkitchen/Recipe")]
pub enum Recipe {
    /// Written by `owner_id`, whose it stays.
    Created {
        owner_id: String,
        title: String,
        description: String,
        ingredients: Vec<Ingredient>,
        /// The steps, in the order they are made.
        instructions: Vec<Instruction>,
        prep_minutes: u32,
        cook_minutes: u32,
        servings: u32,
    },
    /// Rewritten by its owner: everything it says, as a whole. The pictures
    /// its steps showed and no longer name are let go of.
    Edited {
        title: String,
        description: String,
        ingredients: Vec<Ingredient>,
        instructions: Vec<Instruction>,
        prep_minutes: u32,
        cook_minutes: u32,
        servings: u32,
    },
    /// Gone for good, its picture and those of its steps let go of.
    Deleted,
    /// Shown with a picture, in place of the one it had if it had one.
    ImageSet { image: RecipeImage },
    /// Shown without a picture again.
    ImageRemoved,
}

/// What a recipe takes of one thing. Persisted in events: its fields are
/// frozen as the variants are.
#[derive(Debug, Clone, PartialEq, Default, Encode, Decode)]
pub struct Ingredient {
    pub name: String,
    /// How much of it, in `unit`; `None` when the recipe does not say
    /// ("salt").
    pub quantity: Option<f64>,
    /// What `quantity` counts ("g", "tbsp"); `None` for the thing itself
    /// ("2 eggs").
    pub unit: Option<String>,
    /// How it is prepared or what is said of it beside its name ("coupées
    /// en dés", "haché"): shown next to it on its recipe, and left out of
    /// what the groceries merge by. `None` when nothing is.
    pub note: Option<String>,
}

/// How many times a recipe written for `written` people is made to feed
/// `asked`: whole times only, never less than once. A recipe is not cooked
/// by the half: one for 2 is made twice for 3, and feeds 4.
pub fn times(written: u32, asked: u32) -> u32 {
    asked.div_ceil(written.max(1)).max(1)
}

/// How many a recipe written for `written` people feeds once it is made
/// for `asked`: as many as it is made times ([`times`]).
pub fn feeds(written: u32, asked: u32) -> u32 {
    times(written, asked).saturating_mul(written.max(1))
}

/// One step of a recipe. Persisted in events: its fields are frozen as the
/// variants are.
#[derive(Debug, Clone, PartialEq, Eq, Default, Encode, Decode)]
pub struct Instruction {
    pub text: String,
    /// The minutes to wait once the step is done ("bake 25 minutes"), what
    /// a timer is started from; `None` when there is nothing to wait for.
    pub timer_minutes: Option<u32>,
    /// The picture shown with it, when it has one: a use of an image of its
    /// own, as the picture of the recipe is.
    pub image: Option<RecipeImage>,
}

#[cfg(test)]
mod tests {
    use super::{feeds, times};

    #[test]
    fn a_recipe_is_made_whole_times() {
        // As many as it is written for, or fewer: once.
        assert_eq!((times(2, 2), feeds(2, 2)), (1, 2));
        assert_eq!((times(4, 2), feeds(4, 2)), (1, 4));
        assert_eq!((times(4, 1), feeds(4, 1)), (1, 4));
        // More: as many times as feeds them all.
        assert_eq!((times(2, 3), feeds(2, 3)), (2, 4));
        assert_eq!((times(2, 4), feeds(2, 4)), (2, 4));
        assert_eq!((times(2, 5), feeds(2, 5)), (3, 6));
        assert_eq!((times(3, 1000), feeds(3, 1000)), (334, 1002));
        // A recipe for nobody is taken as one for one.
        assert_eq!((times(0, 3), feeds(0, 3)), (3, 3));
        assert_eq!((times(2, 0), feeds(2, 0)), (1, 2));
    }
}
