import os
import tkinter as tk
import ICLP


Settings = {}

def AssignSettings():
	#some basic settings (to later be loaded from txt doc and changed from setup menu later on)
	global ROOT_WIDTH
	ROOT_WIDTH = Settings.get('ROOT_WIDTH')
	global ROOT_HEIGHT
	ROOT_HEIGHT = Settings.get('ROOT_HEIGHT')
	global FILLED_COLOUR_BG 
	FILLED_COLOUR_BG = Settings.get('FILLED_COLOUR_BG')
	global FILLED_COLOUR_BORDER 
	FILLED_COLOUR_BORDER = Settings.get('FILLED_COLOUR_BORDER')
	global BUTTON_COLOUR 
	BUTTON_COLOUR = Settings.get('BUTTON_COLOUR')
	global BUTTON_BORDER_SIZE 
	BUTTON_BORDER_SIZE = Settings.get('BUTTON_BORDER_SIZE')
	global FRAME_COLOUR 
	FRAME_COLOUR = Settings.get('FRAME_COLOUR')
	global FRAME_BORDER_COLOUR 
	FRAME_BORDER_COLOUR = Settings.get('FRAME_BORDER_COLOUR')
	


def OpenSettings():
	dir_path = os.path.dirname(os.path.realpath(__file__))

	SettingsDoc = open(dir_path + "/Settings.txt","r")
	for setting in SettingsDoc:
		print (setting)
		(key, value) = setting.split("\t")
		Settings[key] = value[:-1]
	print (Settings) 



def SaveSettings():
	dir_path = os.path.dirname(os.path.realpath(__file__))

	SettingsDoc = open(dir_path + "/Settings.txt","w")

	for key in Settings:
		SettingsDoc.write(str(key) + "\t" + str(Settings[key]) + "\n")

	print("setting saved")




def ChangePalette():
	SetupPaletteMenu = tk.Tk()
	SetupPaletteMenu.title("Setup Palette")
	SetupPaletteMenu.config(width = 250, height = 300)


	FRAME_COLOUR_LIST = [
	"grey",
	"pink",
	"green"
	] 

	variable = tk.StringVar(SetupPaletteMenu)
	variable.set(FRAME_COLOUR_LIST[0]) # default value

	w = tk.OptionMenu(SetupPaletteMenu, variable, *FRAME_COLOUR_LIST)
	w.pack()

	def Apply():
	    print ("value is:" + variable.get())
	    Settings["FRAME_COLOUR"] = variable.get()
	    SaveSettings()
	    ICLP.CreateFrames()


	button = tk.Button(SetupPaletteMenu, text="Apply", command= Apply)
	button.pack()

	SetupPaletteMenu.mainloop()
