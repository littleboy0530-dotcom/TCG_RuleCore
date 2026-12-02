//! 색 (Color)과 색 집합 (ColorSet)
//! ColorSet은 항상 유색만 표현한다. 비어 있으면 무색.
use serde::{Deserialize, Serialize};
use std::ops::{BitOr,BitOrAssign, BitAnd};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Color{
    Red, Blue, Green, Yellow, Purple
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ColorSet(pub u8);

impl ColorSet {
    pub fn from_color(colors: &[Color]) -> Self{
        let mut result = 0u8;

        if colors.contains(&Color::Red)    {result |=   0b00001;}
        if colors.contains(&Color::Blue)   {result |=   0b00010;}
        if colors.contains(&Color::Green)  {result |=   0b00100;}
        if colors.contains(&Color::Yellow) {result |=   0b01000;}
        if colors.contains(&Color::Purple) {result |=   0b10000;}

        ColorSet(result)
    }

    pub fn from_empty() -> Self{
        ColorSet(0u8)
    }

    pub fn to_color(&self) -> Vec<Color> {
        let mut result = vec![];

        if self.0 & 0b00001 != 0 {result.push(Color::Red);}
        if self.0 & 0b00010 != 0 {result.push(Color::Blue);}
        if self.0 & 0b00100 != 0 {result.push(Color::Green);}
        if self.0 & 0b01000 != 0 {result.push(Color::Yellow);}
        if self.0 & 0b10000 != 0 {result.push(Color::Purple);}

        result
    }
}

impl BitOr for ColorSet{
    type Output = ColorSet;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }    
}

impl BitOrAssign for ColorSet{
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for ColorSet{
    type Output = ColorSet;
    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}
