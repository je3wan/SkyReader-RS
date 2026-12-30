use crate::figure::{Dump, Error, Figure};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub(crate) fn load(path: &Path) -> Result<Figure> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    if len != 1024 {
        return Err(Error::Size(len as usize).into());
    }
    let mut buffer = Vec::with_capacity(1025);
    file.take(1025).read_to_end(&mut buffer)?;
    Ok(Figure::open(&buffer)?)
}

pub(crate) fn save(path: &Path, data: &Dump) -> io::Result<()> {
    let temp = path.with_file_name(format!(".skyreader-{}.tmp", std::process::id()));
    if path == temp {
        return Err(io::Error::other("Choose a different file name."));
    }
    let mut options = File::options();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.create_new(true).write(true).open(&temp)?;
    let temp_path = &temp;
    let result = (move || {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(temp_path, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[test]
fn replace_unicode_filename_and_reload() {
    let path = std::env::temp_dir().join(format!("SkyReader-{}-🌍-测试", std::process::id()));
    fs::create_dir(&path).unwrap();
    let file = path.join("Prüfung — 夢.bin");
    fs::write(&file, b"old").unwrap();
    let mut data = [0; 1024];
    data[16] = 16;
    crate::checksum::seal(&mut data, crate::catalog::Kind::Character);
    save(&file, &data).unwrap();
    assert_eq!(
        load(&file)
            .unwrap()
            .encode(crate::figure::Encoding::Plain)
            .unwrap(),
        data
    );
    fs::remove_dir_all(path).unwrap();
}
