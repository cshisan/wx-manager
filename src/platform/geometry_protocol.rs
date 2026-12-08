const fn wide<const N: usize>(value: &[u8; N]) -> [u16; N] {
    let mut result = [0; N];
    let mut index = 0;
    while index < N {
        result[index] = value[index] as u16;
        index += 1;
    }
    result
}

pub const CARRIER: &[u16] = &wide(b"WxManager.Geometry.Carrier\0");
pub const COOKIE: &[u16] = &wide(b"WxManager.Geometry.Cookie\0");
pub const OWNER: &[u16] = &wide(b"WxManager.Geometry.Owner\0");
pub const TOP: &[u16] = &wide(b"WxManager.Geometry.Top\0");
pub const EDGE: &[u16] = &wide(b"WxManager.Geometry.Edge\0");
pub const READY: &[u16] = &wide(b"WxManager.Geometry.Ready\0");
pub const INSTALL: &[u16] = &wide(b"WxManager.Geometry.Install.v1\0");
pub const RELEASE: &[u16] = &wide(b"WxManager.Geometry.Release.v1\0");
