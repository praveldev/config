//! Unit tests of `#[derive(FromEnv)]` on token streams.

use proc_macro2::TokenStream;
use quote::quote;

use crate::from_env::expand;

/// Returns the messages of the errors in an expansion.
fn messages(output: TokenStream) -> Vec<String> {
    let file: syn::File = syn::parse2(output).unwrap();
    let macros = file.items.into_iter().filter_map(|item| match item {
        syn::Item::Macro(call) => Some(call.mac.parse_body::<syn::LitStr>().unwrap().value()),
        _ => None,
    });
    macros.collect()
}

/// The form of 1.4, with a call for each way to write a field.
#[test]
fn expansion() {
    let output = expand(quote! {
        #[env(prefix = "SHOP_")]
        pub struct Config {
            database_url: Secret<String>,
            #[env("ADDRESS", default = "127.0.0.1:3000")]
            address: SocketAddr,
            #[env(default = 5)]
            retries: u8,
            #[env(nested)]
            r#type: Group,
        }
    });
    let expected = quote! {
        #[automatically_derived]
        #[allow(deprecated, non_snake_case)]
        impl ::pravel_config::FromEnv for Config {
            /// Reads every field, then builds the struct and validates it when it has rules. Returns `None` after a
            /// problem with a field.
            fn from_env(__pravel_env: &mut ::pravel_config::EnvReader<'_>,) -> ::std::option::Option<Self> {
                #[allow(unused_imports)]
                use ::pravel_config::__private::{DetectValidate as _, SkipValidate as _};
                let __pravel_field_database_url =
                    ::pravel_config::EnvReader::required::<Secret<String> >(__pravel_env, "SHOP_DATABASE_URL");
                let __pravel_field_address = ::pravel_config::EnvReader::or_text::<SocketAddr>(
                    __pravel_env, "ADDRESS", "127.0.0.1:3000");
                let __pravel_field_retries =
                    ::pravel_config::EnvReader::or::<u8>(__pravel_env, "SHOP_RETRIES", 5);
                let __pravel_field_type = ::pravel_config::EnvReader::nested::<Group>(__pravel_env);
                let __pravel_settings = Self {
                    database_url: __pravel_field_database_url?,
                    address: __pravel_field_address?,
                    retries: __pravel_field_retries?,
                    r#type: __pravel_field_type?
                };
                (&::pravel_config::__private::ValidateProbe(&__pravel_settings)).__pravel_validate(__pravel_env);
                ::std::option::Option::Some(__pravel_settings)
            }
        }
    };
    let compact = |tokens: TokenStream| tokens.to_string().replace(' ', "");
    assert_eq!(compact(output), compact(expected));
}

/// Every misuse has one error.
#[test]
fn misuse() {
    let field = |attribute: TokenStream| quote!(struct A { #attribute a: u8 });
    for (item, expected) in [
        (
            quote!(
                enum A {
                    B,
                }
            ),
            "`FromEnv` reads a struct",
        ),
        (
            quote!(
                struct A(u8);
            ),
            "`FromEnv` reads a struct",
        ),
        (
            quote!(
                struct A;
            ),
            "`FromEnv` reads a struct",
        ),
        (
            quote!(
                struct A<T> {
                    a: T,
                }
            ),
            "`FromEnv` reads a struct",
        ),
        (field(quote!(#[env])), "`#[env]` takes a name"),
        (field(quote!(#[env()])), "`#[env]` takes a name"),
        (field(quote!(#[env = "A"])), "`#[env]` takes a name"),
        (field(quote!(#[env(1)])), "`#[env]` takes a name"),
        (field(quote!(#[env(name = "A")])), "`#[env]` takes a name"),
        (field(quote!(#[env(prefix = "A")])), "`#[env]` takes a name"),
        (field(quote!(#[env(default)])), "`#[env]` takes a name"),
        (
            field(quote!(#[env("")])),
            "the name of a variable is not empty",
        ),
        (
            field(quote!(#[env("A")] #[env("B")])),
            "the name is given twice",
        ),
        (
            field(quote!(#[env(default = 1, default = 2)])),
            "`default` is given twice",
        ),
        (
            field(quote!(#[env(nested, nested)])),
            "`nested` is given twice",
        ),
        (
            field(quote!(#[env("A", nested)])),
            "a group has no variable of its own",
        ),
        (
            field(quote!(#[env(nested, default = 1)])),
            "a group has no variable of its own",
        ),
        (
            quote!(
                #[env("A")]
                struct A {
                    a: u8,
                }
            ),
            "`#[env]` on a struct takes a prefix",
        ),
        (
            quote!(
                #[env(prefix = A)]
                struct A {
                    a: u8,
                }
            ),
            "`#[env]` on a struct takes a prefix",
        ),
        (
            quote!(
                #[env(prefix = "A", prefix = "B")]
                struct A {
                    a: u8,
                }
            ),
            "`prefix` is given twice",
        ),
        (
            quote!(
                struct A {
                    a: u8,
                    #[env("A")]
                    b: u8,
                }
            ),
            "`A` is read twice",
        ),
    ] {
        let found = messages(expand(item.clone()));
        assert!(
            matches!(found.as_slice(), [only] if only.starts_with(expected)),
            "{item}: expected `{expected}`, found {found:?}"
        );
    }
}
