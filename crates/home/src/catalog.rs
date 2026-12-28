use crate::{
    Finish, Id, Item, Opening, OpeningKind, Paint, Point, Project, Surface, THICKNESS, pt,
};
use Finish::*;
mod duplex;
mod townhouse;
#[derive(Debug, Clone, Copy)]
pub struct Product {
    pub key: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub size: [u32; 3],
    pub color: Paint,
    pub finish: Finish,
    pub cost: u32,
}
macro_rules! stock {($(($key:literal,$name:literal,$cat:literal,$size:expr,$color:expr,$mat:ident,$cost:expr)),* $(,)?)=>{
    pub const CATALOG:&[Product]=&[$(Product{key:$key,name:$name,category:$cat,size:$size,color:$color,finish:$mat,cost:$cost}),*];
}}
#[rustfmt::skip]
stock![
    ("sofa", "Lounge sofa", "Living", [2200,910,820], [105,144,135], Linen, 920),
    ("chair", "Armchair", "Living", [820,850,870], [203,137,87], Linen, 320),
    ("coffee", "Coffee table", "Living", [1100,570,410], [164,114,74], Oak, 180),
    ("plant", "Potted palm", "Decor", [620,620,1480], [70,126,77], Matte, 64),
    ("rug", "Woven rug", "Decor", [2600,1850,15], [202,163,124], Linen, 150),
    ("lamp", "Floor lamp", "Lighting", [420,420,1630], [249,228,182], Linen, 120),
    ("bookcase", "Bookcase", "Storage", [1200,330,2050], [167,117,77], Oak, 310),
    ("console", "Media unit", "Living", [1750,420,540], [160,113,74], Oak, 325),
    ("tv", "Television", "Living", [1340,220,840], [38,47,51], Gloss, 590),
    ("stool", "Stool", "Living", [420,420,460], [193,157,110], Oak, 62),
    ("bench", "Bench", "Living", [1250,440,440], [187,148,101], Oak, 135),
    ("bed", "Double bed", "Bedroom", [1650,2100,1020], [132,159,181], Linen, 830),
    ("single", "Single bed", "Bedroom", [960,2050,920], [182,132,107], Linen, 490),
    ("nightstand", "Bedside table", "Bedroom", [460,420,490], [193,148,99], Oak, 95),
    ("wardrobe", "Wardrobe", "Storage", [1800,620,2300], [225,219,203], Matte, 620),
    ("dresser", "Chest of drawers", "Storage", [1100,510,960], [177,132,94], Oak, 260),
    ("desk", "Writing desk", "Office", [1400,680,760], [194,151,108], Oak, 260),
    ("office", "Desk chair", "Office", [610,610,980], [48,79,98], Linen, 180),
    ("screen", "Monitor", "Office", [590,200,430], [43,51,60], Metal, 220),
    ("table", "Dining table", "Dining", [1600,880,755], [189,141,96], Oak, 440),
    ("dining", "Dining chair", "Dining", [460,490,850], [105,124,96], Matte, 84),
    ("round", "Round table", "Dining", [1080,1080,750], [196,158,109], Oak, 350),
    ("counter", "Kitchen cabinet", "Kitchen", [900,620,915], [101,126,120], Matte, 310),
    ("island", "Kitchen island", "Kitchen", [1700,920,920], [109,137,125], Matte, 690),
    ("sink", "Kitchen sink", "Kitchen", [900,620,925], [113,143,134], Matte, 350),
    ("stove", "Oven & hob", "Kitchen", [600,610,915], [55,69,76], Metal, 480),
    ("fridge", "Refrigerator", "Kitchen", [750,700,1950], [171,184,185], Metal, 680),
    ("washer", "Washing machine", "Kitchen", [600,610,850], [226,228,224], Gloss, 430),
    ("bath", "Bathtub", "Bathroom", [1700,750,610], [238,242,242], Gloss, 590),
    ("shower", "Shower tray", "Bathroom", [900,900,100], [228,231,231], Gloss, 310),
    ("toilet", "Toilet", "Bathroom", [410,670,780], [238,240,236], Gloss, 230),
    ("basin", "Vanity basin", "Bathroom", [780,510,920], [202,174,145], Oak, 340),
    ("pot", "Planter", "Decor", [370,370,610], [95,137,77], Matte, 45),
    ("art", "Framed print", "Decor", [980,55,760], [190,110,76], Matte, 90),
    ("mirror", "Mirror", "Decor", [700,55,1000], [155,187,203], Gloss, 95),
    ("light", "Table lamp", "Lighting", [310,310,500], [240,218,156], Linen, 65),
    ("outlet", "Outlet", "Electrical", [125,32,85], [247,246,238], Matte, 15),
    ("switch", "Light switch", "Electrical", [85,32,85], [245,245,242], Matte, 12),
    ("stairs", "Straight stairs", "Structure", [1000,3500,2800], [175,135,94], Oak, 1600),
    ("roof", "Gable roof", "Structure", [5000,4200,1600], [156,82,61], Tile, 1400),
    ("balcony", "Balcony", "Structure", [2800,1300,1060], [160,160,154], Stone, 1400),
    ("block", "Custom block", "Structure", [800,550,850], [165,158,145], Matte, 0),
    ("chaise", "Chaise longue", "Living", [780,1580,820], [136,156,135], Velvet, 615),
    ("loveseat", "Two-seat sofa", "Living", [1640,820,860], [207,151,108], Linen, 680),
    ("corner-sofa", "Corner sofa", "Living", [2760,1640,840], [110,138,147], Linen, 1250),
    ("sofa-bed", "Sofa bed", "Living", [1980,1420,860], [135,148,151], Linen, 830),
    ("ottoman", "Tufted ottoman", "Living", [1010,600,390], [176,115,74], Leather, 290),
    ("pouf", "Round pouf", "Living", [540,540,415], [185,137,116], Velvet, 135),
    ("rocker", "Rocking chair", "Living", [680,900,995], [203,173,124], Oak, 270),
    ("recliner", "Recliner", "Living", [800,1280,950], [139,102,79], Leather, 585),
    ("cane-chair", "Cane chair", "Living", [675,725,820], [187,151,102], Rattan, 285),
    ("wingback", "Wing chair", "Living", [800,870,1090], [106,127,110], Velvet, 575),
    ("nesting", "Nesting tables", "Living", [1000,560,475], [172,123,83], Walnut, 220),
    ("side-table", "Drum table", "Living", [490,490,505], [186,139,92], Oak, 135),
    ("piano", "Upright piano", "Living", [1480,610,1210], [58,53,51], Gloss, 2100),
    ("speakers", "Hi-fi speakers", "Living", [1040,280,840], [114,77,53], Walnut, 485),
    ("vinyl", "Record player", "Living", [450,365,115], [137,89,61], Walnut, 270),
    ("king-bed", "King bed", "Bedroom", [2020,2160,1120], [128,147,146], Linen, 815),
    ("platform-bed", "Platform bed", "Bedroom", [1770,2180,570], [152,115,86], Walnut, 515),
    ("canopy", "Four-poster bed", "Bedroom", [1690,2160,2250], [126,91,67], Walnut, 1020),
    ("bunk", "Bunk beds", "Bedroom", [1060,2120,1720], [200,161,111], Oak, 675),
    ("loft-bed", "Loft bed & desk", "Bedroom", [1080,2090,1830], [213,185,143], Oak, 770),
    ("cot", "Baby cot", "Bedroom", [720,1350,980], [223,207,181], Matte, 235),
    ("daybed", "Daybed", "Bedroom", [2010,950,840], [164,119,84], Oak, 510),
    ("dressing", "Dressing table", "Bedroom", [1000,445,1520], [213,201,187], Matte, 320),
    ("valet", "Valet stand", "Bedroom", [465,365,1170], [139,96,60], Walnut, 95),
    ("bed-bench", "Bedroom bench", "Bedroom", [1230,465,470], [151,135,125], Velvet, 215),
    ("closet", "Fitted wardrobe", "Storage", [2580,620,2420], [222,214,198], Matte, 1120),
    ("cubicles", "Cube shelves", "Storage", [1120,340,1120], [186,156,112], Oak, 180),
    ("shoe-rack", "Shoe cabinet", "Storage", [960,325,880], [192,156,118], Bamboo, 150),
    ("sideboard", "Sideboard", "Storage", [1870,465,780], [154,106,77], Walnut, 480),
    ("coat-tree", "Coat stand", "Storage", [525,525,1750], [179,137,87], Oak, 98),
    ("coat-rack", "Wall hooks", "Storage", [750,140,165], [182,132,88], Oak, 45),
    ("clothes-rack", "Garment rail", "Storage", [1200,460,1650], [73,78,79], Steel, 125),
    ("ladder-shelf", "Ladder shelves", "Storage", [640,380,1770], [204,165,113], Oak, 185),
    ("floating", "Floating shelves", "Storage", [1070,245,700], [152,112,81], Walnut, 85),
    ("trunk", "Storage trunk", "Storage", [895,485,430], [162,114,78], Leather, 215),
    ("locker", "Tall lockers", "Storage", [960,495,1800], [130,156,156], Metal, 375),
    ("wine-rack", "Wine rack", "Storage", [640,340,700], [158,116,82], Oak, 155),
    ("standing", "Standing desk", "Office", [1500,765,1110], [186,150,106], Oak, 395),
    ("corner-desk", "Corner desk", "Office", [1750,1220,750], [155,118,89], Walnut, 415),
    ("secretary", "Bureau desk", "Office", [910,670,1180], [135,89,61], Walnut, 545),
    ("drafting", "Drafting table", "Office", [1200,800,1020], [209,172,123], Bamboo, 310),
    ("file-unit", "File pedestal", "Office", [410,535,630], [198,206,206], Metal, 170),
    ("file-cabinet", "Filing cabinet", "Office", [480,625,1340], [120,143,147], Steel, 275),
    ("laptop", "Laptop", "Office", [355,258,245], [153,163,166], Steel, 940),
    ("tower", "Computer tower", "Office", [225,425,460], [57,62,70], Metal, 850),
    ("printer", "Printer", "Office", [455,365,255], [205,205,202], Matte, 235),
    ("noticeboard", "Pinboard", "Office", [1000,42,650], [186,146,101], Cork, 45),
    ("easel", "Painting easel", "Office", [665,620,1650], [189,147,98], Oak, 145),
    ("oval", "Oval table", "Dining", [1900,955,755], [156,115,85], Walnut, 575),
    ("tulip", "Pedestal table", "Dining", [1150,1150,750], [237,231,213], Marble, 480),
    ("trestle", "Trestle table", "Dining", [2050,970,755], [182,128,84], Oak, 490),
    ("bistro", "Bistro table", "Dining", [765,765,745], [223,215,203], Marble, 260),
    ("bar-table", "High table", "Dining", [1420,700,1090], [175,133,91], Oak, 380),
    ("barstool", "Bar stool", "Dining", [440,475,940], [154,107,79], Leather, 120),
    ("windsor", "Spindle chair", "Dining", [480,540,930], [190,159,120], Oak, 180),
    ("cantilever", "Cantilever chair", "Dining", [480,560,835], [133,106,82], Leather, 230),
    ("banquette", "Dining booth", "Dining", [1650,575,905], [106,140,132], Velvet, 510),
    ("drinks", "Drinks trolley", "Dining", [795,410,820], [192,146,81], Brass, 205),
    ("pantry", "Tall pantry", "Kitchen", [600,590,2160], [219,214,199], Matte, 530),
    ("wall-cabinet", "Wall cabinet", "Kitchen", [800,350,730], [223,223,212], Matte, 280),
    ("corner-unit", "Corner unit", "Kitchen", [900,900,910], [166,193,179], Matte, 420),
    ("drawers-unit", "Base drawers", "Kitchen", [900,600,910], [165,183,171], Matte, 385),
    ("worktop", "Worktop", "Kitchen", [1820,635,40], [205,191,173], Terrazzo, 175),
    ("cooktop", "Induction hob", "Kitchen", [590,520,42], [45,48,53], Gloss, 445),
    ("hood", "Cooker hood", "Kitchen", [900,495,855], [152,160,169], Steel, 355),
    ("oven-tower", "Oven tower", "Kitchen", [600,610,2160], [203,200,189], Matte, 930),
    ("dishwasher", "Dishwasher", "Kitchen", [598,595,855], [176,182,183], Steel, 505),
    ("wine-fridge", "Wine cooler", "Kitchen", [490,565,840], [68,72,76], Metal, 520),
    ("double-fridge", "French door fridge", "Kitchen", [910,725,1860], [162,167,168], Steel, 1480),
    ("microwave", "Microwave", "Kitchen", [490,390,310], [175,184,184], Steel, 185),
    ("espresso", "Espresso machine", "Kitchen", [340,400,410], [83,99,94], Metal, 325),
    ("kettle", "Kettle", "Kitchen", [215,195,265], [190,101,70], Gloss, 70),
    ("toaster", "Toaster", "Kitchen", [300,188,198], [203,142,88], Gloss, 60),
    ("board", "Chopping board", "Kitchen", [475,275,28], [184,134,85], Bamboo, 28),
    ("stool-step", "Step stool", "Kitchen", [440,455,510], [203,169,125], Oak, 55),
    ("recycling", "Recycling bins", "Kitchen", [725,410,620], [117,138,141], Metal, 140),
    ("linen-cupboard", "Linen cupboard", "Bathroom", [560,390,1870], [220,215,198], Matte, 275),
    ("twin-basin", "Double vanity", "Bathroom", [1440,525,870], [172,134,92], Oak, 730),
    ("pedestal-basin", "Pedestal sink", "Bathroom", [595,460,860], [238,239,236], Gloss, 210),
    ("wall-basin", "Wall basin", "Bathroom", [440,355,210], [231,235,229], Gloss, 125),
    ("slipper", "Freestanding tub", "Bathroom", [1720,780,635], [234,237,232], Gloss, 1025),
    ("corner-bath", "Corner bath", "Bathroom", [1420,1420,550], [227,234,228], Gloss, 720),
    ("shower-stall", "Shower cubicle", "Bathroom", [920,920,2150], [167,179,186], Steel, 610),
    ("rain-shower", "Rain shower", "Bathroom", [255,480,1240], [151,169,173], Steel, 295),
    ("bidet", "Bidet", "Bathroom", [365,565,410], [234,234,230], Gloss, 215),
    ("wall-toilet", "Wall-hung WC", "Bathroom", [375,545,345], [232,232,224], Gloss, 345),
    ("towel-rail", "Heated towel rail", "Bathroom", [545,102,1260], [205,213,218], Metal, 275),
    ("towels", "Towel ladder", "Bathroom", [560,290,1610], [181,146,101], Bamboo, 95),
    ("medicine", "Mirror cabinet", "Bathroom", [765,165,695], [195,204,202], Metal, 210),
    ("bath-mat", "Bath mat", "Bathroom", [835,525,25], [108,151,154], Carpet, 25),
    ("roll", "Paper holder", "Bathroom", [180,155,135], [150,165,167], Steel, 20),
    ("pendant", "Dome pendant", "Lighting", [480,480,770], [65,92,95], Metal, 175),
    ("globe", "Globe pendant", "Lighting", [350,350,680], [229,220,196], Gloss, 160),
    ("chandelier", "Chandelier", "Lighting", [840,840,850], [186,142,84], Brass, 430),
    ("track", "Spotlight track", "Lighting", [1250,155,190], [57,62,64], Metal, 230),
    ("flush", "Ceiling light", "Lighting", [450,450,125], [230,225,209], Matte, 120),
    ("sconce", "Wall sconce", "Lighting", [190,225,390], [193,151,84], Brass, 115),
    ("task-lamp", "Desk lamp", "Lighting", [290,440,530], [111,145,137], Metal, 95),
    ("tripod", "Tripod lamp", "Lighting", [590,590,1580], [203,186,149], Linen, 235),
    ("arc-lamp", "Arc lamp", "Lighting", [430,1320,1910], [131,140,146], Steel, 320),
    ("lantern", "Garden lantern", "Lighting", [295,295,560], [76,87,82], Metal, 105),
    ("circle-rug", "Round rug", "Decor", [1850,1850,19], [181,115,93], Carpet, 240),
    ("runner", "Hall runner", "Decor", [795,2430,18], [142,107,93], Linen, 145),
    ("curtain", "Curtains", "Decor", [2100,182,2260], [201,196,171], Linen, 225),
    ("blind", "Venetian blind", "Decor", [1430,93,1300], [209,186,145], Bamboo, 135),
    ("screen-divider", "Room screen", "Decor", [1530,365,1710], [182,143,98], Rattan, 235),
    ("arched-mirror", "Arch mirror", "Decor", [680,75,1650], [199,160,91], Brass, 245),
    ("round-mirror", "Round mirror", "Decor", [825,62,825], [192,145,92], Brass, 190),
    ("gallery", "Gallery frames", "Decor", [1770,55,965], [157,122,87], Oak, 160),
    ("clock", "Wall clock", "Decor", [365,61,365], [74,88,83], Metal, 65),
    ("vase", "Ceramic vase", "Decor", [250,250,365], [158,183,163], Gloss, 50),
    ("bouquet", "Dried flowers", "Decor", [365,350,580], [198,132,93], Matte, 75),
    ("books", "Books", "Decor", [375,236,285], [128,154,166], Matte, 55),
    ("basket", "Woven basket", "Decor", [515,390,420], [183,147,97], Rattan, 64),
    ("fig", "Fiddle-leaf fig", "Decor", [785,735,1720], [88,135,81], Matte, 165),
    ("cactus", "Cactus", "Decor", [475,455,910], [93,137,109], Matte, 65),
    ("snake-plant", "Snake plant", "Decor", [445,415,840], [100,136,88], Matte, 60),
    ("hanging-plant", "Hanging plant", "Decor", [525,525,895], [84,132,93], Matte, 75),
    ("aquarium", "Aquarium", "Decor", [1090,440,535], [87,114,115], Metal, 295),
    ("lounger", "Sun lounger", "Outdoor", [735,2020,825], [139,164,168], Linen, 285),
    ("patio-chair", "Patio chair", "Outdoor", [570,605,870], [103,133,126], Metal, 120),
    ("garden-bench", "Garden bench", "Outdoor", [1560,635,895], [165,121,81], Oak, 325),
    ("adirondack", "Deck chair", "Outdoor", [740,935,960], [108,143,138], Matte, 235),
    ("picnic", "Picnic table", "Outdoor", [1800,1610,790], [176,138,88], Oak, 410),
    ("parasol", "Parasol", "Outdoor", [2400,2400,2440], [211,174,114], Linen, 250),
    ("grill", "Barbecue", "Outdoor", [1360,590,1160], [66,71,77], Steel, 465),
    ("firepit", "Fire bowl", "Outdoor", [850,850,405], [131,89,65], Metal, 245),
    ("planter-box", "Raised bed", "Outdoor", [1780,755,590], [162,121,87], Oak, 210),
    ("hedge", "Hedge", "Outdoor", [1850,610,1420], [88,134,83], Matte, 160),
    ("tree", "Garden tree", "Outdoor", [2450,2340,3780], [100,144,82], Matte, 375),
    ("fence", "Picket fence", "Outdoor", [2150,120,1050], [211,202,183], Oak, 120),
    ("pergola", "Pergola", "Outdoor", [3540,3080,2620], [170,135,88], Oak, 1620),
    ("pool", "Plunge pool", "Outdoor", [4400,2590,1060], [149,177,177], Mosaic, 3900),
    ("dryer", "Tumble dryer", "Utility", [600,635,855], [222,224,220], Matte, 470),
    ("laundry-stack", "Laundry tower", "Utility", [600,650,1740], [220,225,222], Matte, 985),
    ("utility-sink", "Laundry sink", "Utility", [680,580,915], [194,203,202], Steel, 255),
    ("hamper", "Laundry hamper", "Utility", [490,395,605], [193,159,117], Rattan, 65),
    ("ironing", "Ironing board", "Utility", [1320,394,930], [121,160,169], Linen, 85),
    ("drying-rack", "Drying rack", "Utility", [1870,590,1090], [177,185,187], Steel, 65),
    ("workbench", "Workbench", "Utility", [1780,760,1480], [180,136,92], Oak, 315),
    ("tool-cart", "Tool chest", "Utility", [805,485,960], [174,83,65], Metal, 305),
    ("bike", "Bicycle", "Utility", [1780,520,1090], [112,151,154], Metal, 450),
    ("treadmill", "Treadmill", "Utility", [825,1790,1450], [91,100,110], Metal, 770),
    ("weights", "Weight bench", "Utility", [1230,1310,1280], [87,91,99], Leather, 290),
    ("dog-bed", "Pet bed", "Utility", [870,690,210], [160,146,132], Linen, 95),
    ("pillar", "Round column", "Structure", [390,390,2600], [221,213,201], Plaster, 350),
    ("post", "Timber post", "Structure", [210,210,2600], [172,123,83], Oak, 185),
    ("beam", "Steel beam", "Structure", [3650,185,240], [120,133,138], Steel, 275),
    ("arch", "Garden arch", "Structure", [1520,610,2310], [87,108,97], Metal, 330),
    ("fireplace", "Fireplace", "Structure", [1470,455,1260], [204,190,169], Stone, 895),
    ("stove-wood", "Wood burner", "Structure", [738,565,2550], [75,78,79], Metal, 1120),
    ("awning", "Awning", "Structure", [3210,1730,685], [210,150,108], Linen, 835),
    ("radiator", "Radiator", "Structure", [1110,125,625], [217,220,214], Metal, 280),
    ("split-ac", "Air conditioner", "Structure", [860,228,304], [227,227,221], Matte, 540),
    ("ceiling-fan", "Ceiling fan", "Structure", [1220,1220,345], [157,122,93], Walnut, 290),
    ("stair-rail", "Handrail", "Structure", [2170,98,1010], [152,116,85], Oak, 245),
    ("cornice", "Cornice", "Structure", [2400,95,115], [221,216,203], Plaster, 65),
    ("thermostat", "Thermostat", "Electrical", [136,48,105], [207,211,219], Gloss, 145),
    ("breaker", "Fuse box", "Electrical", [355,118,510], [218,222,215], Matte, 235),
    ("smoke-alarm", "Smoke alarm", "Electrical", [130,130,48], [230,232,228], Matte, 35),
    ("doorbell", "Intercom", "Electrical", [150,63,230], [94,108,116], Metal, 150),
    ("outlet-strip", "Triple outlet", "Electrical", [235,45,82], [215,215,203], Matte, 38),
    ("guardrail", "Balcony guardrail", "Structure", [2200,60,1050], [83,91,97], Metal, 310),
    ("privacy-screen", "Privacy screen", "Structure", [1500,60,2150], [185,201,204], Matte, 260),
    ("curb", "Concrete upstand", "Structure", [2000,110,140], [187,187,181], Concrete, 65),
    ("drop-beam", "Downstand beam", "Structure", [3200,200,180], [236,235,227], Plaster, 255),
    ("soffit", "Boxed soffit", "Structure", [1500,625,220], [236,235,227], Plaster, 180),
    ("chase", "Service shaft", "Structure", [400,460,2550], [227,226,217], Plaster, 230),
    ("downpipe", "Rainwater pipe", "Structure", [110,115,2550], [166,171,176], Steel, 95),
    ("drain", "Drain channel", "Structure", [1000,120,26], [156,160,163], Steel, 80),
    ("tap", "Water tap", "Bathroom", [90,150,140], [164,175,180], Steel, 30),
    ("dcl", "Ceiling light point", "Electrical", [98,98,28], [238,238,232], Matte, 12),
    ("wall-light-point", "Wall light point", "Electrical", [98,18,98], [238,238,232], Matte, 14),
    ("hob-outlet", "32 A cooker outlet", "Electrical", [102,18,102], [244,244,238], Matte, 32),
    ("shutter-feed", "Shutter power supply", "Electrical", [86,14,86], [244,244,238], Matte, 20),
    ("data-outlet", "Network socket", "Electrical", [82,12,82], [242,242,235], Matte, 24),
    ("cable-outlet", "Cable outlet", "Electrical", [86,14,86], [244,244,238], Matte, 18),
    ("panel-cabinet", "Electrical cabinet", "Electrical", [450,270,2400], [231,232,229], Metal, 395),
];
pub const PALETTE: &[(&str, Paint)] = &[
    ("Chalk", [242, 239, 229]),
    ("Sand", [214, 189, 151]),
    ("Oak", [176, 127, 81]),
    ("Walnut", [105, 66, 47]),
    ("Clay", [190, 100, 72]),
    ("Marigold", [225, 164, 68]),
    ("Rose", [192, 139, 145]),
    ("Sage", [146, 163, 129]),
    ("Teal", [64, 123, 118]),
    ("Forest", [53, 89, 72]),
    ("Sky", [145, 180, 201]),
    ("Blue", [64, 102, 155]),
    ("Navy", [39, 60, 87]),
    ("Grey", [147, 151, 149]),
    ("Slate", [78, 87, 92]),
    ("Black", [40, 43, 47]),
];
pub fn make(key: &str, id: Id, pos: Point) -> Option<Item> {
    CATALOG.iter().find(|p| p.key == key).map(|p| {
        let [width, depth, height] = p.size.map(f64::from);
        let elevation = match key {
            "dcl" => crate::HEIGHT - 28.,
            "wall-light-point" => 1751.,
            "shutter-feed" => 1057.,
            "hob-outlet" => 249.,
            "data-outlet" => 259.,
            "cable-outlet" => 257.,
            "tap" => 550.,
            "soffit" => crate::HEIGHT - 220.,
            "drop-beam" => crate::HEIGHT - 180.,
            "art" | "mirror" => 1200.,
            "outlet" => 300.,
            "switch" => 1100.,
            "roof" => 2650.,
            "coat-rack" => 1460.,
            "floating" => 1130.,
            "noticeboard" => 1120.,
            "wall-cabinet" => 1460.,
            "worktop" => 900.,
            "cooktop" => 906.,
            "hood" => 1630.,
            "microwave" => 920.,
            "espresso" => 920.,
            "kettle" => 920.,
            "toaster" => 920.,
            "board" => 920.,
            "wall-basin" => 640.,
            "rain-shower" => 955.,
            "wall-toilet" => 105.,
            "towel-rail" => 510.,
            "medicine" => 1250.,
            "roll" => 630.,
            "pendant" => 1780.,
            "globe" => 1870.,
            "chandelier" => 1700.,
            "track" => 2360.,
            "flush" => 2425.,
            "sconce" => 1550.,
            "curtain" => 165.,
            "blind" => 940.,
            "arched-mirror" => 80.,
            "round-mirror" => 1160.,
            "gallery" => 1050.,
            "clock" => 1510.,
            "hanging-plant" => 1560.,
            "beam" => 2350.,
            "awning" => 1970.,
            "radiator" => 140.,
            "split-ac" => 1960.,
            "ceiling-fan" => 2205.,
            "cornice" => 2485.,
            "thermostat" => 1430.,
            "breaker" => 1250.,
            "smoke-alarm" => 2500.,
            "doorbell" => 1350.,
            "outlet-strip" => 300.,
            _ => 0.,
        };
        let mut item = Item {
            id,
            hidden: false,
            preset: None,
            photo_mask: None,
            photo_views: None,
            lamp: None,
            bulbs: vec![],
            shaft: None,
            height_field: None,
            kind: key.into(),
            name: p.name.into(),
            pos,
            width,
            depth,
            height,
            elevation,
            angle: 0.,
            surface: Surface::new(p.color, p.finish),
            price: p.cost as f64,
            locked: false,
            group: None,
            model: None,
            model_style: None,
            mount: None,
            sections: 3,
            construction: None,
        };
        if matches!(
            key,
            "closet"
                | "wall-cabinet"
                | "pantry"
                | "sideboard"
                | "shoe-rack"
                | "cubicles"
                | "linen-cupboard"
        ) {
            item.sections = match key {
                "wall-cabinet" | "shoe-rack" => 2,
                "pantry" | "linen-cupboard" => 1,
                "sideboard" => 4,
                _ => 3,
            };
            item.configure(crate::Construction::Cabinet(crate::Cabinet::from_item(
                &item,
            )))
            .expect("built-in cabinet settings");
        }
        item
    })
}
impl Project {
    /// Clear inside dimensions of 4 × 3 m and 3 × 3 m, excluding the threshold.
    pub fn prototype() -> Self {
        let mut p = Self::blank();
        p.name = "Adjoining rooms".into();
        let x = 4000. + THICKNESS;
        let end = x + 3000. + THICKNESS;
        let y = 3000. + THICKNESS;
        for (a, b) in [
            ((0., 0.), (x, 0.)),
            ((x, 0.), (end, 0.)),
            ((end, 0.), (end, y)),
            ((end, y), (x, y)),
            ((x, y), (0., y)),
            ((0., y), (0., 0.)),
            ((x, 0.), (x, y)),
        ] {
            p.add_wall(0, a.into(), b.into());
        }
        let id = p.id();
        p.levels[0].walls[6]
            .openings
            .push(Opening::new(id, OpeningKind::Door, y / 2.));
        p.detect_rooms(0).expect("fixture geometry");
        for r in &mut p.levels[0].rooms {
            r.name = if r.center().x < x {
                "Living room"
            } else {
                "Bedroom"
            }
            .into()
        }
        p
    }
    pub fn example() -> Self {
        let mut p = Self::blank();
        p.name = "Alder apartment".into();
        let a = 4800.;
        let b = 8600.;
        let c = 5900.;
        let d = 3500.;
        let corners = [
            pt(0., 0.),
            pt(a, 0.),
            pt(b, 0.),
            pt(b, d),
            pt(b, c),
            pt(a, c),
            pt(0., c),
        ];
        for (i, &v) in corners.iter().enumerate() {
            p.add_wall(0, v, corners[(i + 1) % corners.len()]);
        }
        p.add_wall(0, pt(a, 0.), pt(a, d));
        p.add_wall(0, pt(a, d), pt(a, c));
        p.add_wall(0, pt(a, d), pt(b, d));
        for (wall, offset, kind, width, flip) in [
            (0, 2420., OpeningKind::Window, 2580., false),
            (1, 2070., OpeningKind::Window, 1750., false),
            (3, 1160., OpeningKind::Window, 1120., false),
            (5, 905., OpeningKind::Door, 930., true),
            (6, 3810., OpeningKind::Window, 1550., false),
            (7, 2680., OpeningKind::Door, 900., true),
            (8, 976., OpeningKind::Door, 860., true),
        ] {
            let mut o = Opening::new(p.id(), kind, offset);
            o.width = width;
            o.flip = flip;
            p.levels[0].walls[wall].openings.push(o);
        }
        p.detect_rooms(0).expect("example geometry");
        for r in &mut p.levels[0].rooms {
            let c = r.center();
            if c.x < a {
                r.name = "Living & dining".into()
            } else if c.y < d {
                r.name = "Bedroom".into();
                r.surface.color = [199, 169, 138]
            } else {
                r.name = "Bathroom".into();
                r.surface = Surface::new([184, 203, 202], Tile)
            }
        }
        for (key, x, y, angle, elevation) in [
            ("rug", 1840, 1840, 90, 0),
            ("sofa", 655, 1850, -90, 17),
            ("coffee", 1820, 1810, 90, 16),
            ("chair", 2480, 740, 32, 16),
            ("lamp", 437, 439, 0, 0),
            ("plant", 3940, 490, 0, 0),
            ("console", 4505, 1120, 90, 0),
            ("tv", 4510, 1120, 90, 540),
            ("counter", 520, 5500, 180, 0),
            ("sink", 1420, 5500, 180, 0),
            ("stove", 2170, 5500, 180, 0),
            ("counter", 2920, 5500, 180, 0),
            ("round", 1740, 4080, 0, 0),
            ("dining", 950, 4080, -90, 0),
            ("dining", 2530, 4080, 90, 0),
            ("dining", 1740, 3270, 0, 0),
            ("pot", 1740, 4080, 0, 750),
            ("bed", 7400, 1660, 90, 0),
            ("nightstand", 8240, 510, 0, 0),
            ("nightstand", 8240, 2800, 0, 0),
            ("light", 8240, 510, 0, 490),
            ("light", 8240, 2800, 0, 490),
            ("wardrobe", 5210, 1050, -90, 0),
            ("pot", 5910, 420, 0, 0),
            ("bath", 7500, 5410, 0, 0),
            ("toilet", 8020, 3950, 0, 0),
            ("basin", 6830, 3860, 0, 0),
            ("mirror", 6830, 3600, 0, 1130),
            ("pot", 5230, 5540, 0, 0),
        ] {
            let id = p.add_item(0, key, pt(x as f64, y as f64)).unwrap();
            let item = p.levels[0].items.iter_mut().find(|i| i.id == id).unwrap();
            item.angle = angle as f64;
            item.elevation = elevation as f64;
        }
        p.floor_cost = 35.;
        p.paint_cost = 5.;
        p
    }
    pub fn stress(n: usize) -> Self {
        let mut p = Self::blank();
        p.name = format!("Gallery {n}");
        let cols = (n as f64).sqrt().ceil().max(1.) as usize;
        p.room_rect(
            0,
            Point::ZERO,
            pt(
                cols as f64 * 1900. + 2000.,
                n.div_ceil(cols) as f64 * 1800. + 2000.,
            ),
        )
        .unwrap();
        for i in 0..n {
            p.add_item(
                0,
                ["dining", "chair", "nightstand", "coffee", "stool", "desk"][i % 6],
                pt(
                    1000. + (i % cols) as f64 * 1900.,
                    1000. + (i / cols) as f64 * 1800.,
                ),
            )
            .unwrap();
        }
        p
    }
}

/// Search translated labels without requiring an accented keyboard. Preserve
/// the source text (including custom furniture names) throughout the project.
pub fn search_text(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => result.push('a'),
            'é' | 'è' | 'ê' | 'ë' => result.push('e'),
            'í' | 'ì' | 'î' | 'ï' => result.push('i'),
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => result.push('o'),
            'ú' | 'ù' | 'ü' | 'û' => result.push('u'),
            'ñ' => result.push('n'),
            'ç' => result.push('c'),
            'ß' => result.push_str("ss"),
            'œ' => result.push_str("oe"),
            '\u{300}'..='\u{36f}' => (),
            _ => result.push(c),
        }
    }
    result
}
