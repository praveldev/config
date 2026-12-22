//! `#[derive(FromEnv)]`: reads the fields and their `#[env(..)]`, and writes `impl FromEnv`.

use std::collections::HashSet;

use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::{
    Attribute, Data, DeriveInput, Expr, ExprLit, Field, Fields, Ident, Lit, LitStr, Token, Type,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
    spanned::Spanned,
};

const FIELD_USAGE: &str =
    "`#[env]` takes a name, `default = ..` or `nested`: `#[env(\"PORT\", default = 3000)]`";
const STRUCT_USAGE: &str = "`#[env]` on a struct takes a prefix: `#[env(prefix = \"SHOP_\")]`";

/// The errors of one macro call, reported together.
#[derive(Default)]
struct Errors(Vec<syn::Error>);

impl Errors {
    /// Records an error that points at `tokens`.
    fn push(&mut self, tokens: impl ToTokens, message: impl std::fmt::Display) {
        self.0.push(syn::Error::new_spanned(tokens, message));
    }
}

/// One entry between the parentheses of `#[env(..)]`.
enum Entry {
    /// `"NAME"`.
    Name(LitStr),
    /// `key = value`.
    Value(Ident, Expr),
    /// `nested`, or another word.
    Word(Ident),
}

impl Parse for Entry {
    /// Reads a text, a word, or a word with a value.
    fn parse(input: ParseStream) -> syn::Result<Self> {
        if input.peek(LitStr) {
            return input.parse().map(Self::Name);
        }
        let word = input.call(Ident::parse_any)?;
        if input.parse::<Option<Token![=]>>()?.is_some() {
            return Ok(Self::Value(word, input.parse()?));
        }
        Ok(Self::Word(word))
    }
}

/// How a field is read.
enum Source {
    /// From a variable that must be set, unless the type is an `Option`.
    Required(LitStr),
    /// From a variable, or by decoding a text.
    OrText(LitStr, LitStr),
    /// From a variable, or the value of an expression.
    Or(LitStr, Box<Expr>),
    /// As a struct of its own.
    Nested,
}

/// A field of the struct and where it comes from.
struct Setting {
    name: Ident,
    ty: Type,
    source: Source,
}

/// Expands `#[derive(FromEnv)]`.
pub fn expand(item: TokenStream) -> TokenStream {
    let input = match syn::parse2::<DeriveInput>(item) {
        Ok(input) => input,
        Err(error) => return error.to_compile_error(),
    };
    let mut errors = Errors::default();
    let settings = read_struct(&input, &mut errors);
    if errors.0.is_empty() {
        return implement(&input.ident, &settings);
    }
    let errors = errors.0.iter().map(syn::Error::to_compile_error);
    let stand_in = stand_in(&input);
    quote!(#stand_in #(#errors)*)
}

/// Reads the settings of a struct. An item of another shape is reported.
fn read_struct(input: &DeriveInput, errors: &mut Errors) -> Vec<Setting> {
    const SHAPE: &str = "`FromEnv` reads a struct with named fields and without generics";
    if !input.generics.params.is_empty() {
        errors.push(&input.generics.params, SHAPE);
        return Vec::new();
    }
    let Data::Struct(syn::DataStruct {
        fields: Fields::Named(fields),
        ..
    }) = &input.data
    else {
        errors.push(&input.ident, SHAPE);
        return Vec::new();
    };
    let prefix = read_prefix(&input.attrs, errors);
    let mut known = HashSet::new();
    let mut settings = Vec::new();
    for field in &fields.named {
        let Some(setting) = read_field(field, &prefix, errors) else {
            continue;
        };
        if let Source::Required(name) | Source::OrText(name, _) | Source::Or(name, _) =
            &setting.source
            && !known.insert(name.value())
        {
            let message = format!(
                "`{}` is read twice. Give one of them another name",
                name.value()
            );
            errors.push(name, message);
        }
        settings.push(setting);
    }
    settings
}

/// Returns the entries of every `#[env(..)]`. One that cannot be read is reported with `usage`.
fn read_entries(attributes: &[Attribute], usage: &str, errors: &mut Errors) -> Vec<Entry> {
    let mut entries = Vec::new();
    for attribute in attributes.iter().filter(|one| one.path().is_ident("env")) {
        match attribute.parse_args_with(Punctuated::<Entry, Token![,]>::parse_terminated) {
            Ok(list) if !list.is_empty() => entries.extend(list),
            _ => errors.push(attribute, usage),
        }
    }
    entries
}

/// Returns the prefix of the names that are taken from fields, or an empty one.
fn read_prefix(attributes: &[Attribute], errors: &mut Errors) -> String {
    let mut prefix = None;
    for entry in read_entries(attributes, STRUCT_USAGE, errors) {
        match entry {
            Entry::Value(key, value) if key == "prefix" => match text(&value) {
                Some(_) if prefix.is_some() => errors.push(key, "`prefix` is given twice"),
                Some(text) => prefix = Some(text.value()),
                None => errors.push(value, STRUCT_USAGE),
            },
            Entry::Name(name) => errors.push(name, STRUCT_USAGE),
            Entry::Value(key, _) | Entry::Word(key) => errors.push(key, STRUCT_USAGE),
        }
    }
    prefix.unwrap_or_default()
}

/// Reads a field, or returns `None` after reporting what is wrong with its attributes.
fn read_field(field: &Field, prefix: &str, errors: &mut Errors) -> Option<Setting> {
    let known = errors.0.len();
    let field_name = field.ident.clone()?;
    let (mut name, mut default, mut nested) = (None, None, None);
    for entry in read_entries(&field.attrs, FIELD_USAGE, errors) {
        match entry {
            Entry::Name(text) if text.value().is_empty() => {
                errors.push(text, "the name of a variable is not empty");
            }
            Entry::Name(text) if name.is_some() => errors.push(text, "the name is given twice"),
            Entry::Name(text) => name = Some(text),
            Entry::Value(key, _) if key == "default" && default.is_some() => {
                errors.push(key, "`default` is given twice");
            }
            Entry::Value(key, value) if key == "default" => default = Some(value),
            Entry::Word(word) if word == "nested" && nested.is_some() => {
                errors.push(word, "`nested` is given twice");
            }
            Entry::Word(word) if word == "nested" => nested = Some(word),
            Entry::Value(key, _) | Entry::Word(key) => errors.push(key, FIELD_USAGE),
        }
    }
    if let Some(word) = &nested
        && (name.is_some() || default.is_some())
    {
        errors.push(
            word,
            "a group has no variable of its own. Remove the name and the default",
        );
    }
    if errors.0.len() > known {
        return None;
    }
    let variable = name.unwrap_or_else(|| {
        let text = field_name.unraw().to_string().to_uppercase();
        LitStr::new(&format!("{prefix}{text}"), field_name.span())
    });
    let source = match (nested, default) {
        (Some(_), _) => Source::Nested,
        (None, None) => Source::Required(variable),
        (None, Some(value)) => match text(&value) {
            Some(text) => Source::OrText(variable, text),
            None => Source::Or(variable, Box::new(value)),
        },
    };
    Some(Setting {
        name: field_name,
        ty: field.ty.clone(),
        source,
    })
}

/// Returns the text of a string literal, also of one that comes from an argument of `macro_rules!`.
fn text(value: &Expr) -> Option<LitStr> {
    match value {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) => Some(text.clone()),
        Expr::Group(group) => text(&group.expr),
        _ => None,
    }
}

/// Returns the span for generated tokens at `span`, whose local names user code cannot see.
fn at(span: Span) -> Span {
    Span::mixed_site().located_at(span)
}

impl Setting {
    /// Returns the variable that holds the field until all of them are read.
    fn variable(&self) -> Ident {
        format_ident!(
            "__pravel_field_{}",
            self.name.unraw(),
            span = at(self.name.span())
        )
    }

    /// Writes the call that reads the field. A type that cannot be read is reported at the type.
    fn read(&self) -> TokenStream {
        let (variable, ty) = (self.variable(), &self.ty);
        let reader = quote_spanned!(at(ty.span())=> ::pravel_config::EnvReader);
        let call = match &self.source {
            Source::Required(name) => quote!(#reader::required::<#ty>(__pravel_env, #name)),
            Source::OrText(name, text) => {
                quote!(#reader::or_text::<#ty>(__pravel_env, #name, #text))
            }
            Source::Or(name, value) => quote!(#reader::or::<#ty>(__pravel_env, #name, #value)),
            Source::Nested => quote!(#reader::nested::<#ty>(__pravel_env)),
        };
        quote!(let #variable = #call;)
    }
}

/// Writes `impl FromEnv`, which reads every field before it builds the struct.
fn implement(class: &Ident, settings: &[Setting]) -> TokenStream {
    let reads = settings.iter().map(Setting::read);
    let fields = settings.iter().map(|setting| {
        let (name, variable) = (&setting.name, setting.variable());
        quote!(#name: #variable?)
    });
    quote! {
        #[automatically_derived]
        #[allow(deprecated, non_snake_case)]
        impl ::pravel_config::FromEnv for #class {
            /// Reads every field, then builds the struct and validates it when it has rules. Returns `None` after a
            /// problem with a field.
            fn from_env(
                __pravel_env: &mut ::pravel_config::EnvReader<'_>,
            ) -> ::std::option::Option<Self> {
                #[allow(unused_imports)]
                use ::pravel_config::__private::{DetectValidate as _, SkipValidate as _};
                #(#reads)*
                let __pravel_settings = Self { #(#fields),* };
                (&::pravel_config::__private::ValidateProbe(&__pravel_settings))
                    .__pravel_validate(__pravel_env);
                ::std::option::Option::Some(__pravel_settings)
            }
        }
    }
}

/// Writes an implementation for an item with an error, so that rustc does not also say that there is none.
fn stand_in(input: &DeriveInput) -> TokenStream {
    if !input.generics.params.is_empty() {
        return TokenStream::new();
    }
    let class = &input.ident;
    quote! {
        #[automatically_derived]
        #[allow(deprecated)]
        impl ::pravel_config::FromEnv for #class {
            /// Stands in for a struct that has an error.
            fn from_env(_: &mut ::pravel_config::EnvReader<'_>) -> ::std::option::Option<Self> {
                ::std::option::Option::None
            }
        }
    }
}
