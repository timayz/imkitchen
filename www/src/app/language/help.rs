//! `/{language}/help`: what the tutorial of the application does not say.
//! The application links here, from the browser and from the phone.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{href, page},
    view::{View, view},
};

use super::{ARTICLE, READING, contact, language};
use crate::app::t;

#[page(with(Metadata::new().title(t!(help_meta_title)).description(t!(help_description))))]
pub async fn help(cx: &Cx) -> Result<impl View> {
    // Each part under the name its address ends with (`/en/help#groceries`),
    // in the order the application is gone through.
    let parts = [
        (
            "import",
            t!(help_import_title),
            vec![t!(help_import_1), t!(help_import_2), t!(help_import_3)],
        ),
        (
            "dishes",
            t!(help_dishes_title),
            vec![
                t!(help_dishes_1),
                t!(help_dishes_4),
                t!(help_dishes_2),
                t!(help_dishes_3),
            ],
        ),
        (
            "list",
            t!(help_list_title),
            vec![t!(help_list_1), t!(help_list_2), t!(help_list_3)],
        ),
        (
            "groceries",
            t!(help_groceries_title),
            vec![
                t!(help_groceries_1),
                t!(help_groceries_2),
                t!(help_groceries_3),
            ],
        ),
        (
            "cooking",
            t!(help_cooking_title),
            vec![t!(help_cooking_1), t!(help_cooking_2)],
        ),
        (
            "account",
            t!(help_account_title),
            vec![t!(help_account_1), t!(help_account_2), t!(help_account_3)],
        ),
    ];
    let contents: Vec<_> = parts
        .iter()
        .map(|(id, title, _)| (format!("#{id}"), title.clone()))
        .collect();

    Ok(view! {
        <main class=(READING)>
            super::contents(contents: contents)
            <article class=(ARTICLE)>
                <h1 class="h1">(t!(help_title))</h1>
                <p class="mt-4 text-lg">(t!(help_intro))</p>
                for (id, title, paragraphs) in parts {
                    <section class="mt-8" aria-labelledby=(id)>
                        <h2 id=(id) class="font-serif text-2xl font-normal">(title)</h2>
                        for paragraph in paragraphs {
                            <p class="mt-3">(paragraph)</p>
                        }
                    </section>
                }
                <p class="mt-10 text-sm">
                    <a class="link" href=(href!(contact::contact, language: language(cx)?))>
                        (t!(help_more))
                    </a>
                </p>
            </article>
        </main>
    })
}
