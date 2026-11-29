//! The bookinfo bodies as the common book model and the series listing the core reads.
use provider_common::book::util::{
    add_isbn, clean, json, partial_date, push_unique, rating, text, uint,
};
use provider_common::book::util::{https, language};
use provider_common::book::{BookRecord, Level, ParseError, Person, Provider, Series};
use serde_json::{Value, json as obj};

pub const WORK_NS: &str = "fliks.bookinfo:work";
pub const SERIES_NS: &str = "fliks.bookinfo:series";

/// A numeric id as text; the upstream sends numbers.
fn id(v: &Value, key: &str) -> Option<String> {
    v.get(key)?.as_u64().map(|n| n.to_string())
}

/// `/search` answers the ids of the matches, best first.
pub fn search_work(body: &str) -> Result<Option<String>, ParseError> {
    let v = json(body)?;
    let hits = v
        .as_array()
        .ok_or_else(|| ParseError::Malformed("no hits".into()))?;
    Ok(hits.iter().find_map(|h| id(h, "workId")))
}

pub fn work(body: &str) -> Result<BookRecord, ParseError> {
    let w = json(body)?;
    let work_id =
        id(&w, "ForeignId").ok_or_else(|| ParseError::Malformed("no ForeignId".into()))?;
    let title = text(&w, "Title").ok_or_else(|| ParseError::Malformed("no Title".into()))?;
    let mut r = BookRecord::new(Provider::BookInfo, Level::Work, title);
    let books: &[Value] = w
        .get("Books")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice);
    let best = id(&w, "BestBookId");
    let best = books
        .iter()
        .find(|b| id(b, "ForeignId") == best)
        .or(books.first());
    // The record's `isbn13` is the flat list the host selects from: the best edition's first.
    for b in best.into_iter().chain(books) {
        text(b, "Isbn13")
            .iter()
            .for_each(|i| add_isbn(&mut r.ids.isbn13, i));
    }
    if let Some(b) = best {
        r.language = text(b, "Language").and_then(|l| language(&l));
        r.publisher = text(b, "Publisher");
        r.page_count = uint(b, "NumPages").filter(|n| *n > 0);
        r.description = text(b, "Description");
        r.covers = text(b, "ImageUrl")
            .and_then(|u| https(&u))
            .into_iter()
            .collect();
    }
    r.published = text(&w, "ReleaseDateRaw").and_then(|d| partial_date(&d));
    r.rating = w
        .get("AverageRating")
        .and_then(Value::as_f64)
        .filter(|a| *a > 0.0)
        .and_then(|a| rating(a, uint(&w, "RatingCount")));
    r.subjects = w
        .get("Genres")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(clean)
        .fold(vec![], |mut l, g| {
            push_unique(&mut l, g);
            l
        });
    r.authors = w
        .get("Authors")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Person {
                name: Some(text(a, "Name")?),
                id: None,
            })
        })
        .collect();
    r.series = w
        .get("Series")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let position = s.get("LinkItems").and_then(Value::as_array).and_then(|l| {
                l.iter()
                    .find(|i| id(i, "ForeignWorkId").as_deref() == Some(&work_id))
                    .and_then(|i| text(i, "PositionInSeries"))
            });
            Some(Series {
                name: text(s, "Title")?,
                position,
                id: id(s, "ForeignId"),
                namespace: Some(SERIES_NS.into()),
            })
        })
        .collect();
    r.ids.work = Some(work_id);
    Ok(r)
}

/// A single volume label (`3`, `10.5`, `33A`); an omnibus (`1-3`, `1, 2, 5`) is not a volume.
fn volume_label(p: &str) -> bool {
    let p = p
        .strip_suffix(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(p);
    let (int, frac) = p.split_once('.').unwrap_or((p, "0"));
    [int, frac]
        .iter()
        .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
}

/// The `list` answer of a series: `[{externalId, position}]`, one entry per single volume.
pub fn listing(body: &str) -> Result<Value, ParseError> {
    let s = json(body)?;
    let items = s
        .get("LinkItems")
        .and_then(Value::as_array)
        .ok_or_else(|| ParseError::Malformed("no LinkItems".into()))?;
    Ok(items
        .iter()
        .filter_map(|i| {
            let position = text(i, "PositionInSeries").filter(|p| volume_label(p))?;
            Some(obj!({ "externalId": id(i, "ForeignWorkId")?, "position": position }))
        })
        .collect())
}
