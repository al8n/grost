//! Selectors of two sizes, as a derive writes them: a message with 5 fields, the last of which is a
//! message of its own, and one with 130 places.
use traits::{grost::*, message_selector};

pub struct Address {
  /// `tag = 1`
  pub city: String,
  /// `tag = 2`
  pub street: String,
  /// `tag = 3`
  pub code: String,
}
pub struct User {
  /// `tag = 1`
  pub id: u32,
  /// `tag = 2`
  pub name: String,
  /// `tag = 3`
  pub email: String,
  /// `tag = 4`
  pub admin: u32,
  /// `tag = 5`
  pub address: Address,
}
message_selector!(AddressSelector [] AddressIndex 1 {
  city set_city: <String as Selectable>::Selector = City 0,
  street set_street: <String as Selectable>::Selector = Street 1,
  code set_code: <String as Selectable>::Selector = Code 2,
});
impl Selectable for Address {
  type Selector = AddressSelector;
  type Null = Never;
}
message_selector!(UserSelector [] UserIndex 1 {
  id set_id: <u32 as Selectable>::Selector = Id 0,
  name set_name: <String as Selectable>::Selector = Name 1,
  email set_email: <String as Selectable>::Selector = Email 2,
  admin set_admin: <u32 as Selectable>::Selector = Admin 3,
  address set_address: <Address as Selectable>::Selector = Address 4,
});
impl Selectable for User {
  type Selector = UserSelector;
  type Null = Never;
}

/// `User`, as an older version of the schema has it: `address` is not there yet.
pub struct OldUser {
  pub id: u32,
  pub name: String,
  pub email: String,
}
message_selector!(OldUserSelector [] OldUserIndex 1 {
  id set_id: <u32 as Selectable>::Selector = Id 0,
  name set_name: <String as Selectable>::Selector = Name 1,
  email set_email: <String as Selectable>::Selector = Email 2,
});
impl Selectable for OldUser {
  type Selector = OldUserSelector;
  type Null = Never;
}

// A message with 130 places: 128 numbers, and an address at the last one. Its fourth field was
// taken out, and `reserved(4)` keeps its place, 3.
message_selector!(WideSelector [] WideIndex 17 {
  f0 set_f0: () = F0 0, f1 set_f1: () = F1 1, f2 set_f2: () = F2 2,
  f4 set_f4: () = F4 4, f5 set_f5: () = F5 5, f6 set_f6: () = F6 6,
  f7 set_f7: () = F7 7, f8 set_f8: () = F8 8, f9 set_f9: () = F9 9,
  f10 set_f10: () = F10 10, f11 set_f11: () = F11 11, f12 set_f12: () = F12 12,
  f13 set_f13: () = F13 13, f14 set_f14: () = F14 14, f15 set_f15: () = F15 15,
  f16 set_f16: () = F16 16, f17 set_f17: () = F17 17, f18 set_f18: () = F18 18,
  f19 set_f19: () = F19 19, f20 set_f20: () = F20 20, f21 set_f21: () = F21 21,
  f22 set_f22: () = F22 22, f23 set_f23: () = F23 23, f24 set_f24: () = F24 24,
  f25 set_f25: () = F25 25, f26 set_f26: () = F26 26, f27 set_f27: () = F27 27,
  f28 set_f28: () = F28 28, f29 set_f29: () = F29 29, f30 set_f30: () = F30 30,
  f31 set_f31: () = F31 31, f32 set_f32: () = F32 32, f33 set_f33: () = F33 33,
  f34 set_f34: () = F34 34, f35 set_f35: () = F35 35, f36 set_f36: () = F36 36,
  f37 set_f37: () = F37 37, f38 set_f38: () = F38 38, f39 set_f39: () = F39 39,
  f40 set_f40: () = F40 40, f41 set_f41: () = F41 41, f42 set_f42: () = F42 42,
  f43 set_f43: () = F43 43, f44 set_f44: () = F44 44, f45 set_f45: () = F45 45,
  f46 set_f46: () = F46 46, f47 set_f47: () = F47 47, f48 set_f48: () = F48 48,
  f49 set_f49: () = F49 49, f50 set_f50: () = F50 50, f51 set_f51: () = F51 51,
  f52 set_f52: () = F52 52, f53 set_f53: () = F53 53, f54 set_f54: () = F54 54,
  f55 set_f55: () = F55 55, f56 set_f56: () = F56 56, f57 set_f57: () = F57 57,
  f58 set_f58: () = F58 58, f59 set_f59: () = F59 59, f60 set_f60: () = F60 60,
  f61 set_f61: () = F61 61, f62 set_f62: () = F62 62, f63 set_f63: () = F63 63,
  f64 set_f64: () = F64 64, f65 set_f65: () = F65 65, f66 set_f66: () = F66 66,
  f67 set_f67: () = F67 67, f68 set_f68: () = F68 68, f69 set_f69: () = F69 69,
  f70 set_f70: () = F70 70, f71 set_f71: () = F71 71, f72 set_f72: () = F72 72,
  f73 set_f73: () = F73 73, f74 set_f74: () = F74 74, f75 set_f75: () = F75 75,
  f76 set_f76: () = F76 76, f77 set_f77: () = F77 77, f78 set_f78: () = F78 78,
  f79 set_f79: () = F79 79, f80 set_f80: () = F80 80, f81 set_f81: () = F81 81,
  f82 set_f82: () = F82 82, f83 set_f83: () = F83 83, f84 set_f84: () = F84 84,
  f85 set_f85: () = F85 85, f86 set_f86: () = F86 86, f87 set_f87: () = F87 87,
  f88 set_f88: () = F88 88, f89 set_f89: () = F89 89, f90 set_f90: () = F90 90,
  f91 set_f91: () = F91 91, f92 set_f92: () = F92 92, f93 set_f93: () = F93 93,
  f94 set_f94: () = F94 94, f95 set_f95: () = F95 95, f96 set_f96: () = F96 96,
  f97 set_f97: () = F97 97, f98 set_f98: () = F98 98, f99 set_f99: () = F99 99,
  f100 set_f100: () = F100 100, f101 set_f101: () = F101 101, f102 set_f102: () = F102 102,
  f103 set_f103: () = F103 103, f104 set_f104: () = F104 104, f105 set_f105: () = F105 105,
  f106 set_f106: () = F106 106, f107 set_f107: () = F107 107, f108 set_f108: () = F108 108,
  f109 set_f109: () = F109 109, f110 set_f110: () = F110 110, f111 set_f111: () = F111 111,
  f112 set_f112: () = F112 112, f113 set_f113: () = F113 113, f114 set_f114: () = F114 114,
  f115 set_f115: () = F115 115, f116 set_f116: () = F116 116, f117 set_f117: () = F117 117,
  f118 set_f118: () = F118 118, f119 set_f119: () = F119 119, f120 set_f120: () = F120 120,
  f121 set_f121: () = F121 121, f122 set_f122: () = F122 122, f123 set_f123: () = F123 123,
  f124 set_f124: () = F124 124, f125 set_f125: () = F125 125, f126 set_f126: () = F126 126,
  f127 set_f127: () = F127 127, f128 set_f128: () = F128 128,
  address set_address: AddressSelector = Address 129,
});
