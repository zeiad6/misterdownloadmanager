//! What a link is (Android's Add a link sheet and the share sheet): a web page, a video, an
//! archive, a document, a program, … from the address's own extension and the engine's look-up,
//! so the phone's sheet says what will be added and offers what fits it.

use crate::i18n;

/// What a link's content is, as far as its address and the look-up tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    WebPage,
    Video,
    Audio,
    Image,
    Archive,
    Document,
    Program,
    Torrent,
    Magnet,
    Other,
}

impl Kind {
    /// Its name in the interface's language.
    pub fn label(self) -> String {
        match self {
            Kind::WebPage => i18n::t("Web page"),
            Kind::Video => i18n::t("Video"),
            Kind::Audio => i18n::t("Audio"),
            Kind::Image => i18n::t("Image"),
            Kind::Archive => i18n::t("Archive"),
            Kind::Document => i18n::t("Document"),
            Kind::Program => i18n::t("Program"),
            Kind::Torrent => i18n::t("Torrent"),
            Kind::Magnet => i18n::t("Magnet link"),
            Kind::Other => i18n::t("File"),
        }
        .to_owned()
    }

    /// What `url` is: its scheme (`magnet`), `web_page` when the look-up found a page, else the
    /// extension of `name` (the look-up's file name) or of the address's own path.
    pub fn of(url: &url::Url, name: Option<&str>, web_page: bool) -> Kind {
        if url.scheme() == "magnet" {
            return Kind::Magnet;
        }
        if web_page {
            return Kind::WebPage;
        }
        let ext = name.and_then(extension).or_else(|| extension(url.path()));
        let Some(ext) = ext else {
            return Kind::Other;
        };
        match ext.as_str() {
            "torrent" => Kind::Torrent,
            "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "flv" | "wmv" | "mpg" | "mpeg"
            | "ts" | "m2ts" | "3gp" | "3g2" | "ogv" | "vob" | "asf" | "rm" | "rmvb" => Kind::Video,
            "mp3" | "m4a" | "m4b" | "aac" | "flac" | "wav" | "ogg" | "oga" | "opus" | "wma"
            | "amr" | "mid" | "midi" | "mka" | "aiff" | "aif" => Kind::Audio,
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "svg" | "tif" | "tiff" | "avif"
            | "heic" | "heif" | "ico" | "jfif" => Kind::Image,
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "tbz2" | "xz" | "txz" | "zst"
            | "iso" | "cab" | "lz4" | "lzma" | "zipx" | "jar" | "war" => Kind::Archive,
            "apk" | "apks" | "xapk" | "exe" | "msi" | "msix" | "dmg" | "pkg" | "deb" | "rpm"
            | "appimage" | "bat" | "cmd" | "com" | "sh" | "app" | "ipa" => Kind::Program,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
            | "rtf" | "txt" | "md" | "epub" | "mobi" | "azw3" | "csv" | "tsv" | "xps" | "djvu"
            | "djv" | "pages" | "numbers" | "key" | "tex" | "log" => Kind::Document,
            "html" | "htm" | "xhtml" | "shtml" | "php" | "asp" | "aspx" | "jsp" | "cgi" => {
                Kind::WebPage
            }
            _ => Kind::Other,
        }
    }
}

/// The lowercase extension of a file name or a URL path, when it has a short one.
fn extension(path: &str) -> Option<String> {
    let file = path.rsplit(['/', '\\']).next()?;
    let (stem, ext) = file.rsplit_once('.')?;
    if stem.is_empty()
        || ext.is_empty()
        || ext.len() > 8
        || !ext.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    fn kind(address: &str) -> Kind {
        Kind::of(&Url::parse(address).unwrap(), None, false)
    }

    #[test]
    fn files_are_known_by_their_extension() {
        assert_eq!(kind("https://example.com/movie.MP4"), Kind::Video);
        assert_eq!(kind("https://example.com/song.flac?token=x"), Kind::Audio);
        assert_eq!(kind("https://example.com/photo.webp"), Kind::Image);
        assert_eq!(kind("https://example.com/pack.tar.gz"), Kind::Archive);
        assert_eq!(kind("https://example.com/paper.pdf"), Kind::Document);
        assert_eq!(kind("https://example.com/app-debug.apk"), Kind::Program);
        assert_eq!(kind("https://example.com/thing.torrent"), Kind::Torrent);
        assert_eq!(kind("magnet:?xt=urn:btih:abc"), Kind::Magnet);
        assert_eq!(kind("https://example.com/"), Kind::Other);
        assert_eq!(kind("https://example.com/?file=a.pdf"), Kind::Other);
        assert_eq!(kind("https://example.com/a."), Kind::Other);
    }

    #[test]
    fn a_page_is_a_page() {
        assert_eq!(kind("https://example.com/post.html"), Kind::WebPage);
        assert_eq!(kind("https://example.com/read/some-post"), Kind::Other);
        let url = Url::parse("https://example.com/read/some-post").unwrap();
        assert_eq!(Kind::of(&url, None, true), Kind::WebPage);
        assert_eq!(Kind::of(&url, Some("file.pdf"), true), Kind::WebPage);
        // A file with an unusual address: the look-up's name says what it is.
        let url = Url::parse("https://example.com/download?id=7").unwrap();
        assert_eq!(Kind::of(&url, Some("Video.mp4"), false), Kind::Video);
        assert_eq!(Kind::of(&url, Some(".."), false), Kind::Other);
    }

    #[test]
    fn labels_are_the_interface_words() {
        // In English a test's labels are the English keys themselves.
        assert_eq!(Kind::WebPage.label(), "Web page");
        assert_eq!(Kind::Magnet.label(), "Magnet link");
        assert_eq!(Kind::Other.label(), "File");
    }
}
